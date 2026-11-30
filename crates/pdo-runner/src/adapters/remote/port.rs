//! The [`Runner`] port of a provided Runner: what crosses the link, what the
//! mirror answers.

use crate::domain::contract::wire::mark_daemon_url;
use std::path::Path;
use std::time::{Instant, SystemTime};

use anyhow::{anyhow, Context};
use pdo_session::application::ports::Tmux;
use tracing::{info, warn};

use super::{RemoteRunner, RemoteTmux};
use crate::adapters::files;
use crate::application::sessions::Sessions;
use crate::application::workspaces::DeliverRequest;
use crate::application::{LaunchError, Runner};
use crate::domain::contract::{
    AttemptKey, EventSeq, Hello, LiveAttempt, NodeCommand, NodeEnded, NodeTail, ProtocolMismatch,
    ResumeCommand, RunnerRequest, Sequenced, SessionOp, ToRunner, Welcome,
};
use crate::domain::placement::{run_of_path, Placement};

/// What a launch on the Runner refused as a duplicate starts with.
pub(crate) const ALREADY_LAUNCHED: &str = "already_launched: ";

impl RemoteRunner {
    /// The files the daemon wrote for a launch that the Runner must have:
    /// the Run's artifacts (its inputs overwrite, the rest only fills what is
    /// missing) and the skills delivered into the working directory.
    pub(super) fn seed(&self, run_id: &str, working_dir: &Path) -> anyhow::Result<()> {
        let placement = self.placement(run_id)?;
        let root = &placement.daemon_root;
        let run_worktree =
            pdo_workspace::domain::worktree_layout::worktree_dir_for_run(root, run_id);
        let mut blobs = files::collect(
            root,
            &run_worktree.join(".pdo").join("artifacts"),
            &|rel: &Path| {
                rel.components()
                    .any(|c| c.as_os_str().to_string_lossy().starts_with('_'))
            },
        );
        for skills in [".agents/skills", ".claude/skills"] {
            blobs.extend(files::collect(root, &working_dir.join(skills), &|_| false));
        }
        if blobs.is_empty() {
            return Ok(());
        }
        self.request(
            RunnerRequest::Seed {
                run_id: run_id.to_string(),
                files: blobs,
            },
            self.wiring.timeouts.long,
        )?;
        Ok(())
    }

    pub(super) fn translate(&self, command: &NodeCommand) -> anyhow::Result<NodeCommand> {
        let p = self.placement(&command.key.run_id)?;
        let mut out = command.clone();
        out.repo = p.to_runner(&command.repo);
        out.working_dir = p.to_runner(&command.working_dir);
        let port = self.wiring.daemon_port;
        let mark = |text: &str| mark_daemon_url(&p.text_to_runner(text), port);
        let mark_env = |env: &[(String, String)]| -> Vec<(String, String)> {
            env.iter().map(|(k, v)| (k.clone(), mark(v))).collect()
        };
        out.prompt = mark(&command.prompt);
        out.session_env = mark_env(&command.session_env);
        if let NodeTail::Script { env, .. } = &mut out.tail {
            *env = mark_env(env);
        }
        Ok(out)
    }

    pub(super) fn translate_resume(
        &self,
        command: &ResumeCommand,
    ) -> anyhow::Result<ResumeCommand> {
        let p = self.placement(&command.key.run_id)?;
        let mut out = command.clone();
        out.working_dir = p.to_runner(&command.working_dir);
        let port = self.wiring.daemon_port;
        out.session_env = p
            .env_to_runner(&command.session_env)
            .into_iter()
            .map(|(k, v)| (k, mark_daemon_url(&v, port)))
            .collect();
        Ok(out)
    }

    /// The placement of the Run a daemon path belongs to.
    pub(super) fn placement_of_path(&self, path: &Path) -> anyhow::Result<Placement> {
        let run = run_of_path(path)
            .ok_or_else(|| anyhow!("{} is not a path of a Run", path.display()))?;
        self.placement(&run)
    }

    pub(super) fn remote_tmux(&self) -> RemoteTmux {
        RemoteTmux {
            runner: self.me.clone(),
            socket: format!("runner:{}", self.id),
        }
    }

    pub(super) fn session_op(
        &self,
        session: &str,
        op: SessionOp,
    ) -> anyhow::Result<serde_json::Value> {
        self.request(
            RunnerRequest::Session {
                session: session.to_string(),
                op,
            },
            self.wiring.timeouts.command,
        )
    }

    /// The outputs and transcripts a Fin de nœud carried, into the mirror;
    /// then the mirror on the Runner's branch.
    pub(super) fn mirror_node_end(
        &self,
        request: &DeliverRequest,
        ended: &NodeEnded,
    ) -> anyhow::Result<()> {
        let run_id = &request.key.run_id;
        let placement = self.placement(run_id)?;
        files::write_confined(&placement.daemon_root, &artifacts_of(run_id), &ended.files)
            .context("write the node's outputs into the mirror")?;
        if !ended.transcripts.is_empty() {
            let dir = Self::mirror_transcripts(&placement.daemon_root, run_id).join(
                pdo_harness::domain::claude_transcript::cc_project_dirname(&request.node_worktree),
            );
            files::write_confined(&dir, Path::new(""), &ended.transcripts)
                .context("write the node's transcripts into the mirror")?;
        }
        if ended.commit.is_some() {
            let head = self.follow(run_id)?;
            info!("run {run_id}: mirror at {head} after {}", request.key);
            if request.isolated {
                if let Some(url) = self.run_url(run_id) {
                    let env = self.git_env(run_id, &url, false);
                    if let Err(e) =
                        files::fetch_branch(&placement.daemon_root, &url, &request.sub_branch, &env)
                    {
                        warn!(
                            "run {run_id}: sub-branch {} not mirrored: {e:#}",
                            request.sub_branch
                        );
                    }
                }
            }
        }
        Ok(())
    }
}

impl Runner for RemoteRunner {
    fn hello(&self, hello: &Hello) -> Result<Welcome, ProtocolMismatch> {
        let mismatch = || ProtocolMismatch {
            offered: hello.protocols.clone(),
            spoken: Vec::new(),
        };
        let value = self
            .request(
                RunnerRequest::Hello(hello.clone()),
                self.wiring.timeouts.command,
            )
            .map_err(|_| mismatch())?;
        serde_json::from_value(value).map_err(|_| mismatch())
    }

    fn ack(&self, seq: EventSeq) {
        self.send(&ToRunner::Ack { seq });
    }

    fn resend_unacknowledged(&self) {
        if let Some(link) = self.state().link.clone() {
            self.notify(&link, RunnerRequest::ResendUnacknowledged);
        }
    }

    /// A Runner that cannot answer reports every candidate alive: unknown is
    /// never a death.
    fn inventory(&self, candidates: &[(AttemptKey, String)]) -> Vec<LiveAttempt> {
        let answered = self
            .request(
                RunnerRequest::Inventory {
                    candidates: candidates.to_vec(),
                },
                self.wiring.timeouts.command,
            )
            .and_then(|v| Ok(serde_json::from_value::<Vec<LiveAttempt>>(v)?));
        match answered {
            Ok(live) => {
                let mut state = self.state();
                for l in &live {
                    if let Some((_, session)) = candidates.iter().find(|(k, _)| k == &l.key) {
                        if l.session_alive {
                            state.probes.launched(session);
                        } else {
                            state.probes.killed(session);
                        }
                    }
                }
                live
            }
            Err(e) => {
                warn!(
                    "inventory of the Runner `{}` failed ({e:#}): every candidate kept",
                    self.id
                );
                candidates
                    .iter()
                    .map(|(key, _)| LiveAttempt {
                        key: key.clone(),
                        session_alive: true,
                    })
                    .collect()
            }
        }
    }

    fn launch_node(&self, command: &NodeCommand) -> Result<Sequenced, LaunchError> {
        let launched = (|| {
            self.seed(&command.key.run_id, &command.working_dir)?;
            let translated = self.translate(command)?;
            self.request(
                RunnerRequest::LaunchNode(translated),
                self.wiring.timeouts.command,
            )
        })();
        match launched {
            Ok(value) => {
                let sequenced: Sequenced = serde_json::from_value(value)
                    .map_err(|e| LaunchError::Failed(anyhow!("malformed launch reply: {e}")))?;
                self.state().probes.launched(&command.session);
                Ok(sequenced)
            }
            Err(e) => {
                let message = format!("{e:#}");
                match message.strip_prefix(ALREADY_LAUNCHED) {
                    Some(reason) => Err(LaunchError::AlreadyLaunched {
                        reason: reason.to_string(),
                    }),
                    None => Err(LaunchError::Failed(e)),
                }
            }
        }
    }

    fn launch_infra_session(&self, command: &NodeCommand) -> anyhow::Result<()> {
        self.seed(&command.key.run_id, &command.working_dir)?;
        let translated = self.translate(command)?;
        self.request(
            RunnerRequest::LaunchInfra(translated),
            self.wiring.timeouts.command,
        )?;
        self.state().probes.launched(&command.session);
        Ok(())
    }

    fn resume_node(&self, command: &ResumeCommand) -> anyhow::Result<()> {
        self.seed(&command.key.run_id, &command.working_dir)?;
        let translated = self.translate_resume(command)?;
        self.request(
            RunnerRequest::ResumeNode(translated),
            self.wiring.timeouts.command,
        )?;
        self.state().probes.launched(&command.session);
        Ok(())
    }

    fn harness_binary_available(&self, binary: &str) -> bool {
        self.wiring.local.harness_binary_available(binary)
    }

    fn harness_probe_path(&self) -> String {
        self.wiring.local.harness_probe_path()
    }

    fn release(&self, key: &AttemptKey) {
        if let Some(link) = self.state().link.clone() {
            self.notify(&link, RunnerRequest::Release { key: key.clone() });
        }
    }

    fn forget_run(&self, run_id: &str) {
        if let Ok(link) = self.link() {
            self.notify(
                &link,
                RunnerRequest::ForgetRun {
                    run_id: run_id.to_string(),
                },
            );
        }
        self.state().runs.remove(run_id);
    }

    fn unacknowledged(&self) -> Vec<Sequenced> {
        Vec::new()
    }
}

impl Sessions for RemoteRunner {
    fn session_alive(&self, session: &str) -> bool {
        self.remote_tmux().session_exists(session)
    }

    fn session_closed_at(&self, session: &str) -> Option<SystemTime> {
        self.state().probes.closed_at(session)
    }

    fn last_output_at(&self, session: &str) -> Option<SystemTime> {
        self.state().probes.last_output_at(session)
    }

    fn server_alive(&self) -> Option<bool> {
        self.state().probes.fresh(Instant::now()).then_some(true)
    }

    fn capture(&self, session: &str) -> Option<String> {
        self.remote_tmux().capture(session)
    }

    fn kill_session(&self, session: &str) {
        self.remote_tmux().kill(session);
    }

    fn kill_node_session(&self, _run_id: &str, session: &str, _sandboxed: bool) {
        self.remote_tmux().kill(session);
    }

    fn send_message(&self, session: &str, text: &str) {
        pdo_session::application::messages::send_message(&self.remote_tmux(), session, text);
    }

    fn paste_message(&self, session: &str, text: &str) {
        pdo_session::application::messages::paste_message(&self.remote_tmux(), session, text);
    }

    /// The pane is captured on the Runner and frozen in the mirror, where the
    /// daemon reads it.
    fn freeze_pane(&self, repo_root: &Path, run_id: &str, node_id: &str, iter: i64) -> bool {
        pdo_session::application::reap::snapshot_pane(
            &self.remote_tmux(),
            repo_root,
            run_id,
            node_id,
            iter,
        )
    }

    fn reap_node_session(
        &self,
        repo_root: &Path,
        run_id: &str,
        node_id: &str,
        iter: i64,
        _sandboxed: bool,
    ) -> String {
        let session = pdo_session::domain::names::node_session_name(run_id, node_id, iter);
        pdo_session::application::reap::snapshot_pane(
            &self.remote_tmux(),
            repo_root,
            run_id,
            node_id,
            iter,
        );
        self.state().probes.killed(&session);
        if let Err(e) = self.session_op(
            &session,
            SessionOp::ReapNode {
                run_id: run_id.to_string(),
                node_id: node_id.to_string(),
                iter,
            },
        ) {
            warn!("reap of {session} on Runner `{}`: {e:#}", self.id);
        }
        session
    }
}

/// Where a Runner may write in the daemon's repository for a Run: its
/// artifacts, relative to the repository.
pub(super) fn artifacts_of(run_id: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(".pdo")
        .join("runs")
        .join(run_id)
        .join("worktree")
        .join(pdo_workspace::domain::worktree_layout::RUN_ARTIFACTS_RELATIVE)
}
