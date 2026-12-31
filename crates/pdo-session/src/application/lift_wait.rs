//! The Enter rule of the declared wait (#588 / ADR-0069 §1): the user's typed
//! answer across the PTY bridge lifts the wait of a node, or of a Session
//! hébergée, and takes the floor.

use std::sync::Arc;

use pdo_kernel::authorization::authorize;
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::{info, warn};

use crate::application::declared_wait::{node_target, record_take_over, TERMINAL_SOURCE};
use crate::application::hosted::Hosted;
use crate::application::ports::{NoRunProjects, NodeWaits, RunProjects, TerminalGesture};
use crate::application::typed_input::TypedInput;
use crate::domain::declared_wait::{classify_input, liftable};
use crate::domain::names::{is_hosted_session, parse_session_name, ParsedSession};

/// The Enter rule: every binary frame a browser writes into a **node** session,
/// or a Session hébergée, crosses here, after it reached the pane.
pub struct LiftWait {
    waits: Arc<dyn NodeWaits>,
    typed: Arc<TypedInput>,
    host: Arc<dyn ExtensionHost>,
    projects: Arc<dyn RunProjects>,
    hosted: Option<Arc<Hosted>>,
}

impl LiftWait {
    pub fn new(
        waits: Arc<dyn NodeWaits>,
        typed: Arc<TypedInput>,
        host: Arc<dyn ExtensionHost>,
    ) -> Self {
        Self {
            waits,
            typed,
            host,
            projects: Arc::new(NoRunProjects),
            hosted: None,
        }
    }

    /// The same use case, its Operations in the Projets `projects` gives.
    pub fn with_projects(mut self, projects: Arc<dyn RunProjects>) -> Self {
        self.projects = projects;
        self
    }

    /// The same use case, lifting the waits of the Sessions hébergées of
    /// `hosted` too.
    pub fn with_hosted(mut self, hosted: Arc<Hosted>) -> Self {
        self.hosted = Some(hosted);
        self
    }

    /// Remember typed bytes per session; on an Enter that follows at least one
    /// typed byte since the last declaration, lift the wait if the node awaits on
    /// a declared / refused-completion cause. Never touches a `children_pending`
    /// marker nor a derived wait.
    ///
    /// The first input of `actor` after a take-over or a wait takes the floor:
    /// one `NodeTyped` in the Run's log, or, when it answers a wait, the
    /// `NodeResumed` its Enter writes; the keystrokes that follow write nothing.
    pub async fn note_input(&self, actor: &Actor, session: &str, bytes: &[u8]) {
        if is_hosted_session(session) {
            self.note_hosted_input(actor, session, bytes).await;
            return;
        }
        let (run_id, node_id, iter) = match parse_session_name(session) {
            Some(ParsedSession::NodeRun {
                run_id,
                node_id,
                iter,
            }) => (run_id, node_id, iter),
            _ => return,
        };
        let signal = classify_input(bytes);
        if !signal.typed && !signal.enter {
            return;
        }
        if self
            .typed
            .enter_after_typing(session, signal.typed, signal.enter)
        {
            match self.lift(actor, &run_id, &node_id, iter).await {
                // The answer is this turn's line.
                Ok(true) => {
                    self.typed.takes_floor(session, actor);
                    return;
                }
                Ok(false) => {}
                Err(e) => {
                    warn!("Run {run_id}: failed to lift the wait of {node_id} iter-{iter}: {e}")
                }
            }
        }
        if signal.typed && self.typed.takes_floor(session, actor) {
            self.record_typed(actor, &run_id, &node_id, iter).await;
        }
    }

    /// `actor` took the hand on the terminal of `session`: a node's session
    /// whose pilot changes writes `NodeTakenOver`.
    pub async fn taken_over(&self, actor: &Actor, session: &str) {
        record_take_over(self.waits.as_ref(), &self.typed, actor, session).await;
    }

    /// `NodeTyped` for `actor`'s turn, unless the node waits for a person:
    /// then the Enter of the answer speaks, with its `NodeResumed`.
    async fn record_typed(&self, actor: &Actor, run_id: &str, node_id: &str, iter: i64) {
        let facts = match self.waits.wait_facts(run_id, node_id).await {
            Ok(facts) => facts,
            Err(e) => {
                warn!("Run {run_id}: its log could not be read: {e}");
                return;
            }
        };
        let Some(facts) = facts.filter(|f| f.run_live && !f.is_script) else {
            return;
        };
        let Some(node) = facts.node else { return };
        if liftable(&node, iter) {
            return;
        }
        if let Err(e) = self
            .waits
            .record_terminal_gesture(
                run_id,
                node_id,
                iter,
                TerminalGesture::Typed,
                serde_json::json!({ "source": TERMINAL_SOURCE, "actor": actor }),
            )
            .await
        {
            warn!("Run {run_id}: the input into {node_id} iter-{iter} was not recorded: {e}");
        }
    }

    /// The Enter rule on a Session hébergée: an Enter after a typed byte
    /// lifts its wait.
    async fn note_hosted_input(&self, actor: &Actor, session: &str, bytes: &[u8]) {
        let Some(hosted) = &self.hosted else { return };
        let signal = classify_input(bytes);
        if !self
            .typed
            .enter_after_typing(session, signal.typed, signal.enter)
        {
            return;
        }
        if let Err(e) = hosted.lift_wait(actor, session).await {
            warn!("Failed to lift the wait of hosted session {session}: {e}");
        }
    }

    /// Append `NodeResumed` if the node awaits on a cause a keystroke may lift.
    /// Returns whether anything was written.
    pub async fn lift(
        &self,
        actor: &Actor,
        run_id: &str,
        node_id: &str,
        iter: i64,
    ) -> Result<bool, String> {
        let Some(node) = self
            .waits
            .wait_facts(run_id, node_id)
            .await?
            .and_then(|f| f.node)
        else {
            return Ok(false);
        };
        if !liftable(&node, iter) {
            return Ok(false);
        }
        let operation = Operation::new(ResourceKind::Node, Verb::Action("resume".into()))
            .on(node_target(run_id, node_id))
            .in_projects(self.projects.projects_of_run(run_id).await);
        authorize(self.host.as_ref(), actor, &operation).map_err(|d| d.to_string())?;
        self.waits
            .record_resumed(
                run_id,
                node_id,
                iter,
                // Who answered, for the telemetry's « include the Actor ».
                serde_json::json!({ "source": "pty_enter", "actor": actor }),
            )
            .await?;
        info!("Run {run_id}: node {node_id} iter-{iter} resumed on the user's Enter");
        Ok(true)
    }
}
