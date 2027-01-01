//! The launch and the resume of a session: the agent's or the script's tail
//! in tmux, in the Run's container when sandboxed, and the benign loser of a
//! duplicate told apart from a genuine failure.

use std::path::{Path, PathBuf};

use pdo_session::domain::launch::{ContainerExec, SandboxWrap, SessionTail, ATTEMPT_ENV};
use pdo_session::domain::names::{node_session_iter, parse_session_name, ParsedSession};
use tracing::{info, warn};

use super::EmbeddedRunner;
use crate::application::LaunchError;
use crate::domain::contract::{
    AttemptKey, DeclaredSession, HostedLaunch, Iterations, NodeCommand, NodeTail, ResumeCommand,
    RunnerEvent, Sequenced,
};
use crate::domain::guarantees::Claim;

/// Launch one Tentative: claimed in the launch registry first, so a second
/// launch of the same key launches nothing; then the sessions of the
/// Tentatives it supersedes are stopped ([`stop_superseded`]) — a launch a
/// later Tentative already supersedes is the benign loser — and only then is
/// its own created, carrying its attempt.
pub(super) fn launch_node(
    runner: &EmbeddedRunner,
    command: &NodeCommand,
) -> Result<Sequenced, LaunchError> {
    let _answer = runner.answer_on_drop(&command.session, command.key.attempt);
    if runner.launches().claim(&command.key) == Claim::AlreadyLaunched {
        return Err(LaunchError::AlreadyLaunched {
            reason: format!(
                "Tentative {} is already launched — this launch is a benign no-op",
                command.key
            ),
        });
    }
    stop_superseded(
        runner,
        &command.key,
        command.iterations,
        command.sandbox.is_some(),
    )?;
    match spawn_session(runner, command, Some(command.key.attempt)) {
        Ok(()) => Ok(runner.record(RunnerEvent::NodeLaunched {
            key: command.key.clone(),
            base_sha: None,
        })),
        Err(e) => {
            // `duplicate session` while a session of this name is alive, once
            // every superseded one was stopped, means a WINNER already runs
            // this Tentative, or a later one of its iteration (ADR-0050 §2):
            // this launch is the benign loser. It keeps the claim.
            let msg = format!("{e:#}");
            if msg.contains("duplicate session") && runner.tmux.session_exists(&command.session) {
                return Err(LaunchError::AlreadyLaunched {
                    reason: format!(
                        "tmux reported duplicate session {} and it is alive — losing spawn is \
                         a benign no-op (ADR-0050 §2)",
                        command.session
                    ),
                });
            }
            // The failure is the reply itself: nothing to send again.
            runner.launches().release(&command.key);
            Err(LaunchError::Failed(e))
        }
    }
}

/// A Tentative never adopts the session of another (ADR-0050 §2): stop every
/// live session of the node that runs a Tentative `key` supersedes — at
/// any iteration when the node's iterations follow one another, of its own
/// iteration only when they run side by side (a collection's laps); one that
/// carries no attempt counts as earlier — and give their launches back. A
/// session of the same Tentative, of another node or of another Run is never
/// touched. The session's name carries the iteration, its environment the
/// attempt. A launch and a resume both go through it: a node resumed after
/// the loss of its Runner is a new Tentative too (ADR-0133).
///
/// A live session of a **later** Tentative of the node makes this launch a
/// late one: refused as the benign loser, nothing stopped, so an orphan of an
/// earlier iteration is never born again.
/// Idempotent: a second call finds nothing more to stop.
pub(super) fn stop_superseded(
    runner: &EmbeddedRunner,
    key: &AttemptKey,
    iterations: Iterations,
    sandboxed: bool,
) -> Result<(), LaunchError> {
    let mut sessions: Vec<(i64, Option<u32>, String)> = runner
        .tmux
        .list_pdo_sessions()
        .into_iter()
        .filter_map(|s| {
            let iter = node_session_iter(&s, &key.run_id, &key.node_id)?;
            let attempt = runner
                .tmux
                .session_env(&s, ATTEMPT_ENV)
                .and_then(|a| a.parse::<u32>().ok());
            Some((iter, attempt, s))
        })
        .collect();
    sessions.sort();
    if let Some((iter, Some(attempt), session)) = sessions
        .iter()
        .find(|(iter, attempt, _)| key.superseded_by(*iter, *attempt, iterations))
    {
        return Err(LaunchError::AlreadyLaunched {
            reason: format!(
                "session {session} runs a later Tentative (iteration {iter}, attempt {attempt}) \
                 of the node — this late launch of {key} is a benign no-op (ADR-0050 §2)"
            ),
        });
    }
    for (iter, attempt, session) in sessions {
        if !key.supersedes(iter, attempt, iterations) {
            continue;
        }
        // Its own Tentative only: the session of the same name this launch
        // creates stays in launch.
        if let Some(attempt) = attempt {
            runner.in_launch().stop_tentative(&session, attempt);
        }
        runner.kill_tmux_and_container(&key.run_id, &session, sandboxed);
        info!(
            "{key}: stopped session {session} of an earlier Tentative (attempt {}) before \
             launching its own",
            attempt.map_or("unknown".to_string(), |a| a.to_string())
        );
    }
    runner.launches().release_superseded(key, iterations);
    Ok(())
}

/// The node sessions alive on this Runner's tmux, each with the attempt its
/// environment carries (`None` when it carries none): what a Runner declares
/// at the opening of a link (CORE-502). A dead pane kept for its exit status
/// is no live session; the Pipeline Manager's, a shell's are no node's.
pub(super) fn declare_sessions(runner: &EmbeddedRunner) -> Vec<DeclaredSession> {
    let mut declared: Vec<DeclaredSession> = runner
        .tmux
        .list_pdo_sessions()
        .into_iter()
        .filter(|s| runner.tmux.pane_exit(s).is_none())
        .filter_map(|session| {
            let ParsedSession::NodeRun {
                run_id,
                node_id,
                iter,
            } = parse_session_name(&session)?
            else {
                return None;
            };
            let attempt = runner
                .tmux
                .session_env(&session, ATTEMPT_ENV)
                .and_then(|a| a.parse::<u32>().ok());
            Some(DeclaredSession {
                session,
                run_id,
                node_id,
                iter,
                attempt,
            })
        })
        .collect();
    declared.sort_by(|a, b| a.session.cmp(&b.session));
    declared
}

/// The tmux session of a command, without the launch guard (the Pipeline
/// Manager's, or a Tentative's once claimed: `attempt` posed in its
/// environment at its creation).
pub(super) fn spawn_session(
    runner: &EmbeddedRunner,
    command: &NodeCommand,
    attempt: Option<u32>,
) -> anyhow::Result<()> {
    let session_env = runner.private_env(&command.key.run_id, &command.session_env)?;
    let tail = match &command.tail {
        NodeTail::Agent {
            harness,
            model,
            effort,
            session_id,
        } => SessionTail::Agent {
            harness: harness.as_ref(),
            model: model.as_deref(),
            effort: effort.as_deref(),
            session_id: session_id.as_deref(),
        },
        NodeTail::Script { timeout_secs, env } => SessionTail::Script {
            timeout_secs: *timeout_secs,
            env,
        },
    };
    let sandbox = command.sandbox.as_ref().map(|spec| {
        SandboxExec::new(
            runner.options.docker_cmd_override.as_deref(),
            &command.key.run_id,
            &command.session,
            &command.working_dir,
            &spec.set_env,
        )
    });
    let wrap = sandbox.as_ref().map(SandboxExec::wrap);
    if let Some(hosted) = &command.hosted {
        return pdo_session::application::launch::spawn_hosted(
            runner.tmux.as_ref(),
            &pdo_session::application::launch::HostedAgent {
                session: &command.session,
                daemon_port: runner.options.daemon_port,
                working_dir: &command.working_dir,
                files_in: &hosted.files_in,
                live_dir: &hosted.live_dir,
                prompt: &command.prompt,
                resume: hosted.resume,
                message: None,
                turn_end: command.turn_end(),
                cmd_override: runner.options.tmux_cmd_override.as_deref(),
                extension_env: &session_env,
                attempt,
            },
            tail,
            wrap.as_ref(),
        );
    }
    pdo_session::application::launch::spawn(
        runner.tmux.as_ref(),
        &command.session,
        &command.prompt,
        &command.working_dir,
        &command.key.run_id,
        &command.key.node_id,
        command.key.iter,
        runner.options.daemon_port,
        runner.options.tmux_cmd_override.as_deref(),
        tail,
        wrap.as_ref(),
        command.turn_end(),
        &session_env,
        attempt,
        command.unopened.as_deref(),
    )
}

/// Re-enter a Tentative's session on its pinned conversation: the sessions of
/// the earlier Tentatives of its iteration stopped first ([`stop_superseded`]),
/// so a node resumed as a new Tentative (after the loss of its Runner,
/// ADR-0133) adopts none; one a later Tentative already supersedes is refused.
pub(super) fn resume_node(runner: &EmbeddedRunner, command: &ResumeCommand) -> anyhow::Result<()> {
    let _answer = runner.answer_on_drop(&command.session, command.key.attempt);
    stop_superseded(
        runner,
        &command.key,
        Iterations::SideBySide,
        command.sandbox.is_some(),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let session_env = runner.private_env(&command.key.run_id, &command.session_env)?;
    let sandbox = command.sandbox.as_ref().map(|spec| {
        SandboxExec::new(
            runner.options.docker_cmd_override.as_deref(),
            &command.key.run_id,
            &command.session,
            &command.working_dir,
            &spec.set_env,
        )
    });
    if let Some(hosted) = &command.hosted {
        return resume_hosted(runner, command, hosted, &session_env, sandbox.as_ref());
    }
    let result = pdo_session::application::launch::resume(
        runner.tmux.as_ref(),
        &command.session,
        &command.working_dir,
        &command.key.run_id,
        &command.key.node_id,
        command.key.iter,
        runner.options.daemon_port,
        &command.harness,
        command.effort.as_deref(),
        command.session_id.as_deref(),
        runner.options.tmux_cmd_override.as_deref(),
        sandbox.as_ref().map(SandboxExec::wrap).as_ref(),
        command.turn_end(),
        &session_env,
        Some(command.key.attempt),
        command.message.as_deref(),
    );
    if let Err(e) = &result {
        warn!("resume of {} failed: {e:#}", command.key);
    }
    result
}

/// The agent of a session back in its conversation, once its Run was set
/// aside: launched as it is at its opening, without the identity of its Run.
fn resume_hosted(
    runner: &EmbeddedRunner,
    command: &ResumeCommand,
    hosted: &HostedLaunch,
    session_env: &[(String, String)],
    sandbox: Option<&SandboxExec>,
) -> anyhow::Result<()> {
    pdo_session::application::launch::spawn_hosted(
        runner.tmux.as_ref(),
        &pdo_session::application::launch::HostedAgent {
            session: &command.session,
            daemon_port: runner.options.daemon_port,
            working_dir: &command.working_dir,
            files_in: &hosted.files_in,
            live_dir: &hosted.live_dir,
            prompt: "",
            resume: true,
            message: command.message.as_deref(),
            turn_end: command.turn_end(),
            cmd_override: runner.options.tmux_cmd_override.as_deref(),
            extension_env: session_env,
            attempt: Some(command.key.attempt),
        },
        SessionTail::Agent {
            harness: command.harness.as_ref(),
            model: command.model.as_deref(),
            effort: command.effort.as_deref(),
            session_id: command.session_id.as_deref(),
        },
        sandbox.map(SandboxExec::wrap).as_ref(),
    )
}

/// One session's way into its Run's container: the embedded Runner's
/// `docker exec`, which a Run's ad-hoc shell takes too.
pub struct SandboxExec {
    /// The `docker` binary to invoke (per-daemon override → `"docker"`).
    docker_bin: String,
    run_id: String,
    /// The session marker: **MUST** equal the tmux session name the kill path
    /// uses (`PDO_SBX_SESSION`), or the targeted `/proc` kill misses its tree.
    marker: String,
    /// The session's working dir → `docker exec -w <workdir>` (the load-bearing
    /// cwd inside the container).
    workdir: PathBuf,
    /// The resolved harness's staging-set env (#708), forwarded on the exec.
    set_env: Vec<(String, String)>,
}

impl SandboxExec {
    pub fn new(
        docker_override: Option<&str>,
        run_id: &str,
        marker: &str,
        workdir: &Path,
        set_env: &[(String, String)],
    ) -> Self {
        Self {
            docker_bin: docker_override.unwrap_or("docker").to_string(),
            run_id: run_id.to_string(),
            marker: marker.to_string(),
            workdir: workdir.to_path_buf(),
            set_env: set_env.to_vec(),
        }
    }

    /// The wrap the session launch splices its tail into.
    pub(super) fn wrap(&self) -> SandboxWrap<'_> {
        SandboxWrap {
            exec: self,
            set_env: &self.set_env,
        }
    }
}

impl ContainerExec for SandboxExec {
    fn exec_argv(&self, names: &[String]) -> Vec<String> {
        let mut argv = vec![self.docker_bin.clone()];
        argv.extend(pdo_sandbox::domain::container::exec_prefix_with_env(
            &self.run_id,
            pdo_sandbox::adapters::host::host_uid(),
            pdo_sandbox::adapters::host::host_gid(),
            &self.workdir,
            &self.marker,
            names,
        ));
        argv
    }
}
