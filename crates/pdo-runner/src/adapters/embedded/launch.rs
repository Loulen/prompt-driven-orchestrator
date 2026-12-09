//! The launch and the resume of a session: the agent's or the script's tail
//! in tmux, in the Run's container when sandboxed, and the benign loser of a
//! duplicate told apart from a genuine failure.

use std::path::{Path, PathBuf};

use pdo_session::domain::launch::{ContainerExec, SandboxWrap, SessionTail};
use tracing::warn;

use super::EmbeddedRunner;
use crate::application::LaunchError;
use crate::domain::contract::{NodeCommand, NodeTail, ResumeCommand, RunnerEvent, Sequenced};
use crate::domain::guarantees::Claim;

/// Launch one Tentative: claimed in the launch registry first, so a second
/// launch of the same key launches nothing.
pub(super) fn launch_node(
    runner: &EmbeddedRunner,
    command: &NodeCommand,
) -> Result<Sequenced, LaunchError> {
    if runner.launches().claim(&command.key) == Claim::AlreadyLaunched {
        return Err(LaunchError::AlreadyLaunched {
            reason: format!(
                "Tentative {} is already launched — this launch is a benign no-op",
                command.key
            ),
        });
    }
    match spawn_session(runner, command) {
        Ok(()) => Ok(runner.record(RunnerEvent::NodeLaunched {
            key: command.key.clone(),
            base_sha: None,
        })),
        Err(e) => {
            // `duplicate session` while the session of this very Tentative is
            // alive means a WINNER already runs it (ADR-0050 §2): this launch
            // is the benign loser. It keeps the claim — the winner holds it.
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

/// The tmux session of a command, without the launch guard (the Pipeline
/// Manager's, or a Tentative's once claimed).
pub(super) fn spawn_session(runner: &EmbeddedRunner, command: &NodeCommand) -> anyhow::Result<()> {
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
        sandbox.as_ref().map(SandboxExec::wrap).as_ref(),
        command.turn_end_hook,
        &command.session_env,
    )
}

/// Re-enter a Tentative's session on its pinned conversation.
pub(super) fn resume_node(runner: &EmbeddedRunner, command: &ResumeCommand) -> anyhow::Result<()> {
    let sandbox = command.sandbox.as_ref().map(|spec| {
        SandboxExec::new(
            runner.options.docker_cmd_override.as_deref(),
            &command.key.run_id,
            &command.session,
            &command.working_dir,
            &spec.set_env,
        )
    });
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
        command.turn_end_hook,
        &command.session_env,
        command.message.as_deref(),
    );
    if let Err(e) = &result {
        warn!("resume of {} failed: {e:#}", command.key);
    }
    result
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
