//! The [`Runner`] port of a provided Runner: what crosses the link, what the
//! mirror answers.

use crate::domain::contract::wire::mark_daemon_url;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use anyhow::anyhow;
use pdo_session::application::ports::Tmux;
use tracing::warn;

use super::{RemoteRunner, RemoteTmux};
use crate::application::sessions::Sessions;
use crate::application::{LaunchError, Runner};
use crate::domain::contract::{
    AttemptKey, EventSeq, Hello, HostDiagnostics, LiveAttempt, NodeCommand, NodeTail,
    ProtocolMismatch, ResumeCommand, RunnerRequest, Sequenced, SessionOp, ToRunner, Welcome,
};
use crate::domain::placement::{run_of_path, Placement};

/// What a launch on the Runner refused as a duplicate starts with.
pub(crate) const ALREADY_LAUNCHED: &str = "already_launched: ";

/// What a launch on the Runner refused for want of its harness starts with.
pub(crate) const HARNESS_MISSING: &str = "harness_missing: ";

impl RemoteRunner {
    /// `text` as the Runner reads it: its paths, its relay of the daemon.
    fn text_to_runner(&self, p: &Placement, text: &str) -> String {
        mark_daemon_url(&p.text_to_runner(text), self.wiring.daemon_port)
    }

    pub(super) fn translate(&self, command: &NodeCommand) -> anyhow::Result<NodeCommand> {
        self.check_private_dir(&command.session_env)?;
        let p = self.placement(&command.key.run_id)?;
        let mut out = command.clone();
        out.repo = p.to_runner(&command.repo);
        out.working_dir = p.to_runner(&command.working_dir);
        if let Some(hosted) = &mut out.hosted {
            self.check_session_run()?;
            hosted.files_in = p.to_runner(&hosted.files_in);
            hosted.live_dir = p.to_runner(&hosted.live_dir);
        }
        let mark = |text: &str| self.text_to_runner(&p, text);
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
        self.check_private_dir(&command.session_env)?;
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

    /// Send the launch of `session` (`send`): the session is *en lancement*
    /// until the Runner answers, alive for the sweep (CORE-506). One the
    /// daemon stopped meanwhile does not live on at the answer.
    fn launching<T>(
        &self,
        (session, attempt): (&str, u32),
        send: impl FnOnce() -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        self.mark_launching(session, attempt);
        let answered = send();
        let lives = self
            .state()
            .probes
            .launch_answered(session, attempt, answered.is_ok());
        if answered.is_ok() && !lives {
            warn!(
                "session {session} on Runner `{}`: stopped while it launched",
                self.name
            );
        }
        answered
    }

    /// Tentative `attempt` of `session` in launch, at most as long as its
    /// request may take.
    fn mark_launching(&self, session: &str, attempt: u32) {
        let until = Instant::now() + self.wiring.timeouts.command + Duration::from_secs(5);
        self.state().probes.launching(session, attempt, until);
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
                    self.name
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

    fn expect_launch(&self, key: &AttemptKey, session: &str) {
        self.mark_launching(session, key.attempt);
    }

    fn prompt_as_sent(&self, run_id: &str, prompt: &str) -> String {
        match self.placement(run_id) {
            Ok(p) => self.text_to_runner(&p, prompt),
            Err(_) => prompt.to_string(),
        }
    }

    fn launch_node(&self, command: &NodeCommand) -> Result<Sequenced, LaunchError> {
        let launched = self.launching((&command.session, command.key.attempt), || {
            self.seed(&command.key.run_id, &command.working_dir)?;
            let translated = self.translate(command)?;
            let launched = self.request(
                RunnerRequest::LaunchNode(translated.clone()),
                self.wiring.timeouts.command,
            )?;
            // Only a prompt a session read is kept.
            self.mirror_prompt(&translated);
            anyhow::Ok(launched)
        });
        match launched {
            Ok(value) => serde_json::from_value(value)
                .map_err(|e| LaunchError::Failed(anyhow!("malformed launch reply: {e}"))),
            Err(e) => {
                let message = format!("{e:#}");
                if let Some(reason) = message.strip_prefix(ALREADY_LAUNCHED) {
                    return Err(LaunchError::AlreadyLaunched {
                        reason: reason.to_string(),
                    });
                }
                match message.strip_prefix(HARNESS_MISSING) {
                    Some(reason) => Err(LaunchError::HarnessMissing {
                        reason: self.as_shown(reason),
                    }),
                    None => Err(LaunchError::Failed(e)),
                }
            }
        }
    }

    fn launch_infra_session(&self, command: &NodeCommand) -> anyhow::Result<()> {
        self.launching((&command.session, command.key.attempt), || {
            self.seed(&command.key.run_id, &command.working_dir)?;
            let translated = self.translate(command)?;
            self.request(
                RunnerRequest::LaunchInfra(translated.clone()),
                self.wiring.timeouts.command,
            )?;
            self.mirror_prompt(&translated);
            Ok(())
        })
    }

    fn resume_node(&self, command: &ResumeCommand) -> anyhow::Result<()> {
        // The resumed session writes its transcript again: relayed anew.
        {
            let mut state = self.state();
            state.transcripts_ended.remove(&command.key);
            state.last_delta_taken.remove(&command.key);
        }
        self.launching((&command.session, command.key.attempt), || {
            self.seed(&command.key.run_id, &command.working_dir)?;
            let translated = self.translate_resume(command)?;
            self.request(
                RunnerRequest::ResumeNode(translated),
                self.wiring.timeouts.command,
            )?;
            Ok(())
        })
    }

    /// The daemon's `PATH` says nothing of the Runner's: the launch checks
    /// it there ([`HARNESS_MISSING`]).
    fn harness_binary_available(&self, _run_id: &str, _binary: &str) -> bool {
        true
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
        let mut state = self.state();
        state.runs.remove(run_id);
        state.relayed.retain(|key, _| key.run_id != run_id);
    }

    fn unacknowledged(&self) -> Vec<Sequenced> {
        Vec::new()
    }
}

impl Sessions for RemoteRunner {
    fn session_alive(&self, session: &str) -> bool {
        self.remote_tmux().session_exists(session)
    }

    fn session_dead(&self, session: &str) -> bool {
        self.state().probes.known_dead(session, Instant::now())
    }

    fn session_in_launch(&self, session: &str) -> bool {
        self.state().probes.in_launch(session, Instant::now())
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

    /// Those its Runner sent with its last probes: none from a Runner
    /// before revision 6, never the daemon's.
    fn host_diagnostics(&self, _session: &str) -> HostDiagnostics {
        self.state().probes.host().cloned().unwrap_or_default()
    }

    /// Decided on the Runner, which reads the Tentative the session runs.
    fn stop_tentative(&self, key: &AttemptKey, session: &str, _sandboxed: bool) -> bool {
        self.remote_tmux().stop_declared(session, Some(key.attempt))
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
    fn freeze_pane(&self, run_dir: &Path, run_id: &str, node_id: &str, iter: i64) -> bool {
        pdo_session::application::reap::snapshot_pane(
            &self.remote_tmux(),
            run_dir,
            run_id,
            node_id,
            iter,
        )
    }

    fn reap_node_session(
        &self,
        run_dir: &Path,
        run_id: &str,
        node_id: &str,
        iter: i64,
        _sandboxed: bool,
    ) -> String {
        let session = pdo_session::domain::names::node_session_name(run_id, node_id, iter);
        pdo_session::application::reap::snapshot_pane(
            &self.remote_tmux(),
            run_dir,
            run_id,
            node_id,
            iter,
        );
        let op = SessionOp::ReapNode {
            run_id: run_id.to_string(),
            node_id: node_id.to_string(),
            iter,
        };
        self.stopping(&session, || {
            self.session_op(&session, op)
                .inspect_err(|e| warn!("reap of {session} on Runner `{}`: {e:#}", self.name))
                .is_ok()
        });
        session
    }
}
