//! The answer to a **native question** (CORE-349, ADR draft « l'outil de
//! question natif déclare et lève l'attente par les hooks du harnais »): the
//! harness's hook after its native question tool runs `pdo wait-user --lift`,
//! and the `declared` wait of the token's node lifts — `NodeResumed`, source
//! `harness_answer`. The hook before the tool declares through the ordinary
//! [`crate::application::declared_wait::DeclareWait`].

use std::sync::Arc;

use pdo_kernel::authorization::authorize;
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::{info, warn};

use crate::application::declared_wait::{node_target, DeclareWaitError, TypedInput};
use crate::application::ports::{NoRunProjects, NodeWaits, RunProjects};
use crate::domain::declared_wait::{answer_liftable, WaitRefusal, SOURCE_HARNESS_ANSWER};
use crate::domain::names::node_session_name;

/// `POST /runs/{run_id}/nodes/{node_id}/wait-user/lift`.
pub struct LiftOnAnswer {
    waits: Arc<dyn NodeWaits>,
    typed: Arc<TypedInput>,
    host: Arc<dyn ExtensionHost>,
    projects: Arc<dyn RunProjects>,
}

impl LiftOnAnswer {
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
        }
    }

    /// The same use case, its Operations in the Projets `projects` gives.
    pub fn with_projects(mut self, projects: Arc<dyn RunProjects>) -> Self {
        self.projects = projects;
        self
    }

    /// The user answered in the dialog: lift the `declared` wait of
    /// `(node, iter)`. Anything else (a refused completion, a `children_pending`
    /// marker, a node that does not wait, an older iteration, a Run no longer
    /// live) is left alone: `Ok(false)`, nothing written. Authorized as the
    /// wait's own gesture (`wait_user`): the hook runs with the node's token.
    pub async fn execute(
        &self,
        actor: &Actor,
        run_id: &str,
        node_id: &str,
        iter: i64,
    ) -> Result<bool, DeclareWaitError> {
        let operation = Operation::new(ResourceKind::Node, Verb::Action("wait_user".into()))
            .on(node_target(run_id, node_id))
            .in_projects(self.projects.projects_of_run(run_id).await);
        authorize(self.host.as_ref(), actor, &operation).map_err(DeclareWaitError::Refused)?;
        self.on_node(actor, run_id, node_id, iter).await
    }

    /// [`Self::execute`], its Operation asked by the caller.
    pub(crate) async fn on_node(
        &self,
        actor: &Actor,
        run_id: &str,
        node_id: &str,
        iter: i64,
    ) -> Result<bool, DeclareWaitError> {
        let facts = self
            .waits
            .wait_facts(run_id, node_id)
            .await
            .map_err(|_| DeclareWaitError::Wait(WaitRefusal::RunNotFound))?;
        let Some(node) = facts.filter(|f| f.run_live).and_then(|f| f.node) else {
            return Ok(false);
        };
        if !answer_liftable(&node, iter) {
            return Ok(false);
        }
        self.waits
            .record_resumed(
                run_id,
                node_id,
                iter,
                serde_json::json!({ "source": SOURCE_HARNESS_ANSWER, "actor": actor }),
            )
            .await
            .map_err(|e| {
                warn!("Run {run_id}: the answer of {node_id} iter-{iter} was not recorded: {e}");
                DeclareWaitError::Wait(WaitRefusal::RunNotLive)
            })?;
        self.typed.forget(&node_session_name(run_id, node_id, iter));
        info!(
            "Run {run_id}: node {node_id} iter-{iter} resumed on the answer to its native question"
        );
        Ok(true)
    }
}
