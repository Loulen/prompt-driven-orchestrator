//! Piloting a terminal: what the PTY bridge asks of the context for each
//! browser connection — may it attach or only watch, how, who pilots, and what
//! its keystrokes do to a declared wait.

use std::sync::{Arc, OnceLock};

use pdo_harness::probes::Keystroke;
use pdo_kernel::authorization::{authorize, authorize_read, Denied};
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tokio::sync::watch;
use tracing::warn;

use crate::application::declared_wait::LiftWait;
use crate::application::ignore_size::follow_ignore_size;
use crate::application::pilot_guard::authorize_pilot;
use crate::application::ports::{
    projects_of_session, NoRunProjects, RemoteTerminal, RemoteTerminals, RunProjects, Tmux,
};
use crate::application::session_ledger::SessionLedger;
use crate::application::shared_terminal::SharedTerminalRegistry;
use crate::domain::names::parse_session_name;
use crate::domain::shared_terminal::ConnId;

/// How a connection is let into a terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    /// It may drive the terminal: type into it, take control of it.
    Drives,
    /// It may only watch; the sentence says why it cannot type.
    ReadOnly(String),
}

pub struct Terminals {
    registry: Arc<SharedTerminalRegistry>,
    tmux: Arc<dyn Tmux>,
    lift: LiftWait,
    host: Arc<dyn ExtensionHost>,
    projects: Arc<dyn RunProjects>,
    ledger: Arc<SessionLedger>,
    /// Where the terminals of the sessions running elsewhere open, once the
    /// runner context plugged it (CORE-388).
    remote: OnceLock<Arc<dyn RemoteTerminals>>,
}

impl Terminals {
    pub fn new(tmux: Arc<dyn Tmux>, lift: LiftWait, host: Arc<dyn ExtensionHost>) -> Self {
        Self {
            registry: Arc::default(),
            ledger: Arc::new(SessionLedger::new(tmux.clone(), host.clone())),
            tmux,
            lift,
            host,
            projects: Arc::new(NoRunProjects),
            remote: OnceLock::new(),
        }
    }

    /// Plug where the terminals of the sessions running elsewhere open
    /// (CORE-388). Once; a second call is ignored.
    pub fn route_remote(&self, remote: Arc<dyn RemoteTerminals>) {
        if self.remote.set(remote).is_err() {
            warn!("the remote terminals were plugged twice; the second is ignored");
        }
    }

    /// The terminal of `session` when it runs elsewhere, `None` when it runs
    /// on this daemon's tmux.
    pub fn open_remote(&self, session: &str, cols: u16, rows: u16) -> Option<RemoteTerminal> {
        self.remote.get()?.open(session, cols, rows)
    }

    /// Whether `session` is *en lancement*: a terminal opened now attaches
    /// once its launch answered.
    pub fn in_launch(&self, session: &str) -> bool {
        self.remote.get().is_some_and(|r| r.in_launch(session))
    }

    /// The same use case, announcing who takes control of a terminal in
    /// `ledger` (CORE-61).
    pub fn with_ledger(mut self, ledger: Arc<SessionLedger>) -> Self {
        self.ledger = ledger;
        self
    }

    /// The same use case over `registry`, shared with the gestures that read
    /// who pilots a terminal.
    pub fn with_registry(mut self, registry: Arc<SharedTerminalRegistry>) -> Self {
        self.registry = registry;
        self
    }

    /// The same use case, its Operations in the Projets `projects` gives.
    pub fn with_projects(mut self, projects: Arc<dyn RunProjects>) -> Self {
        self.lift = self.lift.with_projects(projects.clone());
        self.projects = projects;
        self
    }

    /// How `actor` may open a terminal on `session`: not at all when the
    /// Garde de pilotage of a Session hébergée refuses it, with that refusal
    /// and no read-only fallback; then to drive it with `session` × `attach`;
    /// else read-only with `session` × `read`, the sentence of the attach's
    /// refusal saying why; else not at all, with the read's refusal.
    pub async fn admit(&self, actor: &Actor, session: &str) -> Result<Admission, Denied> {
        authorize_pilot(self.host.as_ref(), self.projects.as_ref(), actor, session)?;
        let attach = self.operation(session, "attach").await;
        let Err(refused) = authorize(self.host.as_ref(), actor, &attach) else {
            return Ok(Admission::Drives);
        };
        let read = Operation::new(ResourceKind::Session, Verb::Read)
            .on(session)
            .in_projects(attach.projects);
        authorize_read(self.host.as_ref(), actor, &read)?;
        Ok(Admission::ReadOnly(refused.sentence().to_string()))
    }

    /// Whether `session` has a terminal to open: a session of this daemon's
    /// tmux, or a Run's, which may run on another machine (its runner says
    /// so when the PTY opens).
    pub fn exists(&self, session: &str) -> bool {
        let of_a_run = parse_session_name(session).is_some_and(|s| s.run_id().is_some());
        of_a_run || self.tmux.session_exists(session)
    }

    /// Who is connected to which session, and who pilots.
    pub fn registry(&self) -> &SharedTerminalRegistry {
        &self.registry
    }

    /// The argv of the `tmux attach` the bridge runs in its PTY.
    pub fn attach_argv(&self, session: &str, ignore_size: bool) -> Vec<String> {
        self.tmux.attach_argv(session, ignore_size)
    }

    /// Keep the client of `client_pid` in line with its role, until the
    /// connection leaves.
    pub fn follow_ignore_size(
        &self,
        client_pid: u32,
        wanted: watch::Receiver<bool>,
    ) -> impl std::future::Future<Output = ()> + Send + 'static {
        follow_ignore_size(self.tmux.clone(), client_pid, wanted)
    }

    /// A spectator takes control (#870). Only a spectator's request does
    /// anything; the registry flips the roles, the `ignore-size` of both postes'
    /// clients and the read-only filter. A take-over that changed the pilot is
    /// announced (CORE-61) and kept in the Run's log; a refused one, or one
    /// with no effect, is not.
    /// The Garde de pilotage of a Session hébergée is asked first.
    pub async fn take_control(&self, actor: &Actor, session: &str, id: ConnId) -> bool {
        if let Err(denied) =
            authorize_pilot(self.host.as_ref(), self.projects.as_ref(), actor, session)
        {
            warn!("Take control of {session} refused by its pilot guard: {denied}");
            return false;
        }
        let operation = self.operation(session, "take_control").await;
        if let Err(denied) = authorize(self.host.as_ref(), actor, &operation) {
            warn!("Take control of {session} refused: {denied}");
            return false;
        }
        let taken = self.registry.take_control(session, id);
        if taken {
            self.ledger.taken_over(actor, session);
            self.lift.taken_over(actor, session).await;
        }
        taken
    }

    /// The connection of `actor` that just joined `session` drives it: it is
    /// the first to attach, or the hand came to its poste (CORE-61). Announced
    /// as a take-over, and kept in the Run's log when the pilot changes; a
    /// spectator who joins announces nothing.
    pub async fn joined_as_driver(&self, actor: &Actor, session: &str) {
        self.ledger.taken_over(actor, session);
        self.lift.taken_over(actor, session).await;
    }

    /// Take `session` out of tmux's copy mode, over once the pane is back to
    /// its end: what is written next reaches the program (CORE-693).
    pub async fn leave_copy_mode(&self, session: &str) {
        let (tmux, session) = (self.tmux.clone(), session.to_string());
        let _ = tokio::task::spawn_blocking(move || tmux.leave_copy_mode(&session)).await;
    }

    /// Interrupt the agent of `session`: the daemon presses the key itself,
    /// out of copy mode and whole, where an Escape byte written to an attached
    /// client would only leave copy mode, or be dropped with a client that
    /// goes before tmux's `escape-time` (CORE-693). `false` when tmux refused
    /// it (the session is gone).
    pub async fn interrupt(&self, session: &str) -> bool {
        let (tmux, session) = (self.tmux.clone(), session.to_string());
        tokio::task::spawn_blocking(move || tmux.send_keystroke(&session, &Keystroke::INTERRUPT))
            .await
            .unwrap_or(false)
    }

    /// A binary frame reached the pane: the Enter rule of the declared wait
    /// (#588 / ADR-0069 §1). Called after the write, so the bridge never delays
    /// input.
    pub async fn note_input(&self, actor: &Actor, session: &str, bytes: &[u8]) {
        self.lift.note_input(actor, session, bytes).await;
    }

    async fn operation(&self, session: &str, action: &str) -> Operation {
        Operation::new(ResourceKind::Session, Verb::Action(action.into()))
            .on(session)
            .in_projects(projects_of_session(self.projects.as_ref(), session).await)
    }
}
