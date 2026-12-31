//! The declared wait's two use cases (#588 / ADR-0069 §1): declare it
//! (`pdo wait-user`, the daemon on a refused unreleased completion, or the
//! harness's turn end on an interactive node, CORE-364), and lift it on the
//! user's Enter across the PTY bridge.

use std::sync::Arc;

use pdo_kernel::authorization::{authorize, Denied};
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::{info, warn};

use crate::application::ports::{NoRunProjects, NodeWaits, RunProjects, TerminalGesture, Tmux};
use crate::domain::declared_wait::{
    check_target, lifted_by_background_work, plan_declaration, plan_turn_end, DeclareOutcome,
    NodeWaitFacts, WaitRefusal, CAUSE_COMPLETION_NOT_RELEASED, CAUSE_DECLARED,
    COMPLETION_NOT_RELEASED_MESSAGE, SOURCE_AGENT_RESUMED,
};
use crate::domain::names::{node_session_name, parse_session_name, ParsedSession, HOSTED_NODE};
use crate::domain::proposed_answers::{proposed_answers, ProposedAnswers};
use crate::domain::secret_request::plan_secret_request;

pub use crate::application::lift_wait::LiftWait;
pub use crate::application::typed_input::TypedInput;

/// Where a take-over or a turn of speech comes from: the terminal's bridge.
pub const TERMINAL_SOURCE: &str = "pty";

/// `actor` took the hand on the terminal of `session`, from its bridge or by
/// an answer written on its behalf: a node's session whose pilot changes
/// writes `NodeTakenOver`, once per change of pilot. An iteration that already
/// ended (a `script` node done before the browser attached, a Run over) takes
/// nothing: there is no hand left to take.
pub(crate) async fn record_take_over(
    waits: &dyn NodeWaits,
    typed: &TypedInput,
    actor: &Actor,
    session: &str,
) {
    let Some(ParsedSession::NodeRun {
        run_id,
        node_id,
        iter,
    }) = parse_session_name(session)
    else {
        return;
    };
    if !holds_session(waits, &run_id, &node_id, iter).await {
        return;
    }
    if !typed.pilot(session, actor) {
        return;
    }
    if let Err(e) = waits
        .record_terminal_gesture(
            &run_id,
            &node_id,
            iter,
            TerminalGesture::TakenOver,
            serde_json::json!({ "source": TERMINAL_SOURCE, "actor": actor }),
        )
        .await
    {
        warn!("Run {run_id}: the take-over of {node_id} iter-{iter} was not recorded: {e}");
    }
}

/// Whether `(node, iter)` of a live Run still holds its session, as the Run's
/// log says. An unreadable log answers yes: a take-over is never lost to it.
async fn holds_session(waits: &dyn NodeWaits, run_id: &str, node_id: &str, iter: i64) -> bool {
    match waits.wait_facts(run_id, node_id).await {
        Ok(Some(facts)) => {
            facts.run_live
                && facts.node.is_some_and(|node| {
                    node.iterations
                        .iter()
                        .any(|attempt| attempt.iter == iter && attempt.holds_session)
                })
        }
        Ok(None) => false,
        Err(_) => true,
    }
}

/// The node an Operation on a wait targets: `<run>/<node>`.
pub(crate) fn node_target(run_id: &str, node_id: &str) -> String {
    format!("{run_id}/{node_id}")
}

/// Why a wait was not declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclareWaitError {
    Refused(Denied),
    Wait(WaitRefusal),
}

/// `POST /runs/{run_id}/nodes/{node_id}/wait-user`.
pub struct DeclareWaitCommand {
    pub run_id: String,
    pub node_id: String,
    pub iter: i64,
    pub message: Option<String>,
    /// The answers proposed with the wait (`--option`, repeatable; CORE-367),
    /// raw: the use case normalises them.
    pub options: Vec<String>,
    /// The user may pick several of them (`--multi`); refused without one.
    pub multi: bool,
}

pub struct DeclareWait {
    waits: Arc<dyn NodeWaits>,
    tmux: Arc<dyn Tmux>,
    typed: Arc<TypedInput>,
    host: Arc<dyn ExtensionHost>,
    projects: Arc<dyn RunProjects>,
}

impl DeclareWait {
    pub fn new(
        waits: Arc<dyn NodeWaits>,
        tmux: Arc<dyn Tmux>,
        typed: Arc<TypedInput>,
        host: Arc<dyn ExtensionHost>,
    ) -> Self {
        Self {
            waits,
            tmux,
            typed,
            host,
            projects: Arc::new(NoRunProjects),
        }
    }

    /// The same use case, its Operations in the Projets `projects` gives.
    pub fn with_projects(mut self, projects: Arc<dyn RunProjects>) -> Self {
        self.projects = projects;
        self
    }

    /// The agent (or the operator) declares the wait, with the answers it
    /// proposes. Accepted on any node holding a live session; refused by name
    /// otherwise, or for `multi` with no option; a no-op on a repeat.
    pub async fn execute(
        &self,
        actor: &Actor,
        command: DeclareWaitCommand,
    ) -> Result<DeclareOutcome, DeclareWaitError> {
        let operation = Operation::new(ResourceKind::Node, Verb::Action("wait_user".into()))
            .on(node_target(&command.run_id, &command.node_id))
            .in_projects(self.projects.projects_of_run(&command.run_id).await);
        authorize(self.host.as_ref(), actor, &operation).map_err(DeclareWaitError::Refused)?;
        let proposed = proposed_answers(&command.options, command.multi)
            .map_err(|_| DeclareWaitError::Wait(WaitRefusal::MultiWithoutOptions))?;
        self.declare(
            &command.run_id,
            &command.node_id,
            command.iter,
            CAUSE_DECLARED,
            command.message.as_deref(),
            &proposed,
        )
        .await
        .map_err(DeclareWaitError::Wait)
    }

    /// The daemon's own declaration on a refused unreleased completion
    /// (ADR-0069 §1): an internal transition, never authorized, best-effort —
    /// it never changes the refusal itself.
    pub async fn on_completion_not_released(&self, run_id: &str, node_id: &str, iter: i64) {
        if let Err(refusal) = self
            .declare(
                run_id,
                node_id,
                iter,
                CAUSE_COMPLETION_NOT_RELEASED,
                Some(COMPLETION_NOT_RELEASED_MESSAGE),
                &ProposedAnswers::default(),
            )
            .await
        {
            warn!(
                "Run {run_id}: refused completion of {node_id} could not declare the wait ({})",
                refusal.slug()
            );
        }
    }

    /// The agent of the Run de session `run_id` declares it waits for a
    /// person, saying `message`: its Operation was asked on the session.
    pub(crate) async fn on_session_run(
        &self,
        run_id: &str,
        message: Option<&str>,
    ) -> Result<DeclareOutcome, WaitRefusal> {
        let none = ProposedAnswers::default();
        self.declare(run_id, HOSTED_NODE, 1, CAUSE_DECLARED, message, &none)
            .await
    }

    /// The turn of the agent of the Run de session `run_id` ended: the rule of
    /// [`Self::on_turn_end`], its Operation asked on the session.
    pub(crate) async fn on_session_turn_end(
        &self,
        run_id: &str,
    ) -> Result<DeclareOutcome, WaitRefusal> {
        self.turn_end(run_id, HOSTED_NODE, 1).await
    }

    /// The agent of `(node, iter)` requested the secret `name` (`pdo secret
    /// request`): the run context authorized it and knows the Run lacks it.
    pub async fn on_secret_requested(
        &self,
        run_id: &str,
        node_id: &str,
        iter: i64,
        name: &str,
    ) -> Result<DeclareOutcome, WaitRefusal> {
        self.declare_with(run_id, node_id, iter, |node| {
            plan_secret_request(node, name)
        })
        .await
    }

    /// The harness signalled the turn end of `(node, iter)` (CORE-364, its
    /// `Stop` hook under `claude`): an interactive node now waits on its user,
    /// cause `turn_ended`. `Noop` on a node that is not interactive, that
    /// already shows another wait — never replaced, but for the wait on a
    /// harness's dialog, answered since; a `turn_ended` wait is refreshed
    /// (CORE-495) — or whose agent still has background work open:
    /// it waits on that work, whose end will wake it (CORE-496, ADR-0113 §1).
    /// Such a turn end lifts a `turn_ended` wait still shown from an earlier
    /// turn: the agent went back to work before the sweep saw it.
    /// Authorized as the wait's own gesture (`wait_user`): the hook runs with
    /// the node's token.
    pub async fn on_turn_end(
        &self,
        actor: &Actor,
        run_id: &str,
        node_id: &str,
        iter: i64,
    ) -> Result<DeclareOutcome, DeclareWaitError> {
        let operation = Operation::new(ResourceKind::Node, Verb::Action("wait_user".into()))
            .on(node_target(run_id, node_id))
            .in_projects(self.projects.projects_of_run(run_id).await);
        authorize(self.host.as_ref(), actor, &operation).map_err(DeclareWaitError::Refused)?;
        self.turn_end(run_id, node_id, iter)
            .await
            .map_err(DeclareWaitError::Wait)
    }

    /// The daemon's liveness sweep saw the turn end of `(node, iter)` on a
    /// harness no hook reports it for (`copilot`, CORE-498, ADR-0113): the
    /// same rule as [`Self::on_turn_end`], an internal transition, never
    /// authorized, best-effort — a refusal is logged.
    pub async fn on_swept_turn_end(&self, run_id: &str, node_id: &str, iter: i64) {
        if let Err(refusal) = self.turn_end(run_id, node_id, iter).await {
            warn!(
                "Run {run_id}: the turn end of {node_id} iter-{iter} seen by the sweep could not \
                 declare the wait ({})",
                refusal.slug()
            );
        }
    }

    /// A turn end: the `turn_ended` wait of an interactive node, unless
    /// background work is open.
    async fn turn_end(
        &self,
        run_id: &str,
        node_id: &str,
        iter: i64,
    ) -> Result<DeclareOutcome, WaitRefusal> {
        if self.waits.background_work_open(run_id, node_id, iter).await {
            return self.turn_end_at_work(run_id, node_id, iter).await;
        }
        self.declare_with(run_id, node_id, iter, |node| plan_turn_end(node, iter))
            .await
    }

    /// A turn end while background work is open: no wait declared, and a
    /// `turn_ended` wait an earlier turn left is lifted (`NodeResumed`, source
    /// `agent_resumed`). Best-effort on the lift: the outcome stays `Noop`.
    async fn turn_end_at_work(
        &self,
        run_id: &str,
        node_id: &str,
        iter: i64,
    ) -> Result<DeclareOutcome, WaitRefusal> {
        let facts = self
            .waits
            .wait_facts(run_id, node_id)
            .await
            .map_err(|_| WaitRefusal::RunNotFound)?;
        check_target(facts.as_ref(), iter)?;
        let lift = facts
            .and_then(|f| f.node)
            .is_some_and(|node| lifted_by_background_work(&node, iter));
        if lift {
            match self
                .waits
                .record_resumed(
                    run_id,
                    node_id,
                    iter,
                    serde_json::json!({ "source": SOURCE_AGENT_RESUMED }),
                )
                .await
            {
                Ok(()) => info!(
                    "Run {run_id}: node {node_id} iter-{iter} ended a turn on open background \
                     work; the wait of its earlier turn end is lifted"
                ),
                Err(e) => warn!(
                    "declared wait: failed to lift the turn-end wait of {node_id} in {run_id}: {e}"
                ),
            }
        }
        Ok(DeclareOutcome::Noop)
    }

    /// Append one `NodeAwaitingUser` with `{cause, message, options, multi}`
    /// unless the node already awaits on exactly that, and forget any keystroke
    /// typed before the declaration (the Enter rule counts from here).
    async fn declare(
        &self,
        run_id: &str,
        node_id: &str,
        iter: i64,
        cause: &str,
        message: Option<&str>,
        proposed: &ProposedAnswers,
    ) -> Result<DeclareOutcome, WaitRefusal> {
        self.declare_with(run_id, node_id, iter, |node| {
            plan_declaration(node, cause, message, proposed)
        })
        .await
    }

    /// Append the `NodeAwaitingUser` `plan` gives for the node's facts, once the
    /// node is known to hold a live session; nothing when `plan` gives none.
    async fn declare_with(
        &self,
        run_id: &str,
        node_id: &str,
        iter: i64,
        plan: impl FnOnce(&NodeWaitFacts) -> Option<(serde_json::Value, DeclareOutcome)>,
    ) -> Result<DeclareOutcome, WaitRefusal> {
        let facts = self
            .waits
            .wait_facts(run_id, node_id)
            .await
            .map_err(|_| WaitRefusal::RunNotFound)?;
        check_target(facts.as_ref(), iter)?;
        // The projection says the node holds a session; tmux has the last word. A
        // pane that died before the sweep noticed must not park the run on a
        // question nobody can answer in it (FP #793, finding 3).
        let session = node_session_name(run_id, node_id, iter);
        if !self.tmux.session_exists(&session) {
            return Err(WaitRefusal::NodeSessionNotLive);
        }
        let node = facts
            .and_then(|f| f.node)
            .ok_or(WaitRefusal::NodeSessionNotLive)?;
        let Some((payload, outcome)) = plan(&node) else {
            return Ok(DeclareOutcome::Noop);
        };
        let cause = payload["cause"]
            .as_str()
            .unwrap_or(CAUSE_DECLARED)
            .to_string();
        let shown = payload["message"].as_str().map(str::to_string);
        if let Err(e) = self
            .waits
            .record_awaiting(run_id, node_id, iter, payload)
            .await
        {
            warn!(
                "declared wait: failed to append NodeAwaitingUser for {node_id} in {run_id}: {e}"
            );
            return Err(WaitRefusal::RunNotLive);
        }
        self.typed.forget(&session);
        info!(
            "Run {run_id}: node {node_id} iter-{iter} declared a wait ({cause}{})",
            shown.map(|m| format!(": {m}")).unwrap_or_default()
        );
        Ok(outcome)
    }
}
