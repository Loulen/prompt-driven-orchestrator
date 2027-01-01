//! The embedded Runner: the execution of a Run inside the daemon — tmux on
//! the daemon's private socket, git worktrees and merges, the Docker
//! container of a sandboxed Run. It implements the whole
//! [`crate::application::Runner`] port; the decision side never reaches the
//! mechanics but through it.

mod in_launch;
mod launch;
mod mirror;
mod private_dir;
mod reads;
mod sandbox;
mod secrets;
mod sessions;
mod workspaces;

pub use in_launch::EMBEDDED_LAUNCH_BOUND;
pub use launch::SandboxExec;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pdo_extension_api::RunnerPrivateDirs;
use pdo_sandbox::application::ports::SandboxProfileRepository;
use pdo_session::application::ports::Tmux;

use crate::application::transport::EventSink;
use crate::application::Runner;
use crate::domain::contract::{
    negotiate, AttemptKey, EventSeq, Hello, LiveAttempt, ProtocolMismatch, RunnerEvent, Sequenced,
    Welcome, PROTOCOL_VERSION,
};
use crate::domain::end_of_run::RunTidy;
use crate::domain::guarantees::{LaunchRegistry, Outbox, SessionsInLaunch};

/// The name the embedded Runner goes by on the link.
pub const EMBEDDED_RUNNER: &str = "embedded";

/// The daemon's knobs the embedded Runner reads.
#[derive(Debug, Clone, Default)]
pub struct EmbeddedOptions {
    /// The daemon's port: a session calls home on it.
    pub daemon_port: u16,
    /// Replaces the harness tail of a node session (per-daemon test seam).
    pub tmux_cmd_override: Option<String>,
    /// Replaces the `docker` binary of the sandbox wiring (per-daemon test seam).
    pub docker_cmd_override: Option<String>,
    /// Replaces `$HOME` for the sandbox staging and the harness descriptors.
    pub sandbox_home_override: Option<PathBuf>,
    /// Replaces this process's binary as the `pdo` mounted into the containers.
    pub pdo_bin_override: Option<PathBuf>,
    /// Who makes the Dossiers privés of the Runs. `None`: this Runner, under
    /// `~/.pdo/private`.
    pub private_dirs: Option<Arc<dyn RunnerPrivateDirs>>,
}

/// The embedded Runner.
pub struct EmbeddedRunner {
    tmux: Arc<dyn Tmux>,
    profiles: Arc<dyn SandboxProfileRepository>,
    options: EmbeddedOptions,
    launches: Mutex<LaunchRegistry>,
    /// The sessions whose launch is reserved and not answered yet: alive for
    /// the sweep while tmux creates them (CORE-679).
    in_launch: Mutex<SessionsInLaunch>,
    outbox: Mutex<Outbox>,
    sink: Arc<dyn EventSink>,
    /// Serializes the merge-back of a delivery into a Run's branch.
    merge_lock: tokio::sync::Mutex<()>,
}

impl EmbeddedRunner {
    pub fn new(
        tmux: Arc<dyn Tmux>,
        profiles: Arc<dyn SandboxProfileRepository>,
        sink: Arc<dyn EventSink>,
        options: EmbeddedOptions,
    ) -> Arc<Self> {
        Arc::new(Self {
            tmux,
            profiles,
            options,
            launches: Mutex::new(LaunchRegistry::default()),
            in_launch: Mutex::new(SessionsInLaunch::default()),
            outbox: Mutex::new(Outbox::default()),
            sink,
            merge_lock: tokio::sync::Mutex::new(()),
        })
    }

    pub fn options(&self) -> &EmbeddedOptions {
        &self.options
    }

    fn docker_bin(&self) -> &str {
        self.options
            .docker_cmd_override
            .as_deref()
            .unwrap_or("docker")
    }

    fn outbox(&self) -> std::sync::MutexGuard<'_, Outbox> {
        self.outbox.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn launches(&self) -> std::sync::MutexGuard<'_, LaunchRegistry> {
        self.launches.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Stop the sessions of the Tentatives `key` supersedes, before its
    /// launch or its resume (which do it too): `Err` when a later Tentative
    /// already runs. The `pdo runner` mode calls it first, so that no call of
    /// an earlier session is ever taken for the new Tentative's.
    pub(crate) fn stop_superseded(
        &self,
        key: &crate::domain::contract::AttemptKey,
        iterations: crate::domain::contract::Iterations,
        sandboxed: bool,
    ) -> Result<(), crate::application::LaunchError> {
        launch::stop_superseded(self, key, iterations, sandboxed)
    }

    /// The node sessions alive here with their Tentative: what a Runner
    /// declares at the opening of a link (CORE-502).
    pub fn declare_sessions(&self) -> Vec<crate::domain::contract::DeclaredSession> {
        launch::declare_sessions(self)
    }

    /// Whether `session` is alive here and still runs the Tentative
    /// `attempt` (none: it carries none) — what it was declared with: a
    /// declared session is stopped only then (CORE-502).
    pub fn runs_declared(&self, session: &str, attempt: Option<u32>) -> bool {
        self.tmux.session_exists(session)
            && self
                .tmux
                .session_env(session, pdo_session::domain::launch::ATTEMPT_ENV)
                .and_then(|a| a.parse::<u32>().ok())
                == attempt
    }

    /// Number `event`, keep it when reliable, and send it: an event no command
    /// answers with (the heartbeat).
    pub fn emit(&self, event: RunnerEvent) -> Sequenced {
        let sequenced = self.outbox().push(event);
        self.sink.send(sequenced.clone());
        sequenced
    }

    /// Number `event` and keep it when reliable, without sending it: the
    /// caller answers with it directly (the reply of a command), or sends it
    /// itself to learn whether it left (a live report).
    pub(crate) fn record(&self, event: RunnerEvent) -> Sequenced {
        self.outbox().push(event)
    }
}

impl Runner for EmbeddedRunner {
    fn hello(&self, hello: &Hello) -> Result<Welcome, ProtocolMismatch> {
        let protocol = negotiate(hello, &[PROTOCOL_VERSION])?;
        // The embedded Runner shares the daemon's disk: it relays nothing.
        Ok(Welcome {
            protocol,
            runner: EMBEDDED_RUNNER.to_string(),
            revision: 0,
            inherited_sessions_stopped: None,
            instance: None,
            sessions: Vec::new(),
            harnesses: None,
        })
    }

    fn ack(&self, seq: EventSeq) {
        self.outbox().ack(seq);
    }

    fn resend_unacknowledged(&self) {
        let pending = self.outbox().unacknowledged();
        for event in pending {
            self.sink.send(event);
        }
    }

    /// The session is *en lancement* from now (CORE-679): tmux creates it
    /// while the sweep may already look for it.
    fn expect_launch(&self, key: &AttemptKey, session: &str) {
        self.mark_in_launch(session, key.attempt);
    }

    /// What tmux holds, never what the daemon expects: boot recovery judges
    /// on it.
    fn inventory(&self, candidates: &[(AttemptKey, String)]) -> Vec<LiveAttempt> {
        candidates
            .iter()
            .map(|(key, session)| LiveAttempt {
                key: key.clone(),
                session_alive: self.tmux.session_exists(session),
            })
            .collect()
    }

    fn launch_node(
        &self,
        command: &crate::domain::contract::NodeCommand,
    ) -> Result<Sequenced, crate::application::LaunchError> {
        launch::launch_node(self, command)
    }

    fn launch_infra_session(
        &self,
        command: &crate::domain::contract::NodeCommand,
    ) -> anyhow::Result<()> {
        launch::spawn_session(self, command, None)
    }

    fn resume_node(
        &self,
        command: &crate::domain::contract::ResumeCommand,
    ) -> Result<(), crate::application::LaunchError> {
        launch::resume_node(self, command).map_err(crate::application::LaunchError::Failed)
    }

    fn harness_binary_available(&self, _run_id: &str, binary: &str) -> bool {
        self.options.tmux_cmd_override.is_some()
            || pdo_harness::adapters::binary_path::binary_available(binary)
    }

    fn harness_probe_path(&self) -> String {
        pdo_harness::adapters::binary_path::harness_probe_path()
    }

    fn release(&self, key: &AttemptKey) {
        self.launches().release(key);
    }

    fn forget_run(&self, run_id: &str) {
        self.launches().forget_run(run_id);
    }

    /// The same rule as a provided Runner's, on the daemon's machine: the
    /// sessions of the Run on the daemon's socket, the processes whose
    /// working directory is in its run directory.
    fn end_of_run(
        &self,
        run_id: &str,
        run_dir: &std::path::Path,
        tidy: RunTidy,
        stopping: crate::application::Stopping,
    ) {
        let tmux = self.tmux.clone();
        let stopped = crate::adapters::processes::Tidier::new(tmux.as_ref()).tidy(
            run_id,
            &[run_dir.to_path_buf()],
            tidy,
            &|session| tmux.kill(session),
            || drop(stopping),
        );
        crate::adapters::processes::log_stopped(run_id, tidy, &stopped);
    }

    fn unacknowledged(&self) -> Vec<Sequenced> {
        self.outbox().unacknowledged()
    }
}

/// In-memory doubles of the mechanics, for the tests of this crate and of
/// the run context (feature `testing`).
#[cfg(any(test, feature = "testing"))]
pub mod testing;

#[cfg(test)]
mod tests;
