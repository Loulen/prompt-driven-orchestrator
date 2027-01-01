//! `RetryNode`: the canvas's Retry button. What a retry would invalidate is
//! [`super::retry_preview`].

use std::sync::Arc;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use tracing::{error, info};

use crate::application::events::load_projected;
use crate::application::gesture;
use crate::application::node_known::unknown_node;
use crate::application::operations::on_node;
use crate::application::rearm_sandbox::{rearm_as, Refusal};
use crate::application::reopen::{needs_reopen, preview_reopen, OnEndedRun};
use crate::application::retry_respawn::Respawn;
use crate::domain::retry_target::RetryTarget;
use crate::domain::{retry_verdict, transition_guard};
use crate::Runs;
use pdo_kernel::Actor;
use pdo_pipeline::domain::pipeline;

/// `RetryNode`: the operator retries a node (the canvas's Retry button): its
/// downstream is invalidated and it spawns again, reopening a terminal Run.
#[derive(Debug, Clone)]
pub struct RetryNode {
    pub run_id: String,
    pub node_id: String,
    /// The item to replay in a collection; without it, the node's current one.
    pub iter: Option<i64>,
}

impl Runs {
    /// Retry / Play (`POST /runs/{id}/nodes/{node}/retry`, the canvas Retry button).
    ///
    /// Three things hold this handler together, and each is load-bearing:
    ///
    /// 1. **Head probe** ([`transition_guard::retry_run_precondition`]) — the FIRST
    ///    gesture, before the stop and before the two `invalidate_nodes`. Being first is
    ///    the point: `NodeInvalidated` is not a lifecycle transition, so the guard never
    ///    refuses it, and a probe placed any later would leave the self-invalidation
    ///    committed — freezing the node `pending` for ever. The predicate is
    ///    run-liveness ALONE, not a synthetic `NodeStarted`: retry re-spawns a
    ///    Running/Completed node, both of which `validate_start` refuses.
    /// 2. **Route the (re)spawn through `node_spawn::spawn_node`** ([`Respawn`]), the
    ///    reference primitive (ADR-0009 addendum), not the legacy
    ///    `node_primitives::start_node`, so the transition guard, the sandbox
    ///    precondition, the atomic admission cap and the orphan-reap-on-abort all come
    ///    for free.
    /// 3. **Map the `SpawnOutcome` truthfully** ([`retry_verdict`]) rather than answering
    ///    an unconditional `200`. The success body keeps the historical
    ///    `{iter, invalidated}` root contract the canvas reads.
    pub async fn retry_node(self: &Arc<Self>, actor: &Actor, command: RetryNode) -> Response {
        let run_id = command.run_id.clone();
        gesture::by(actor, &run_id, self.retry_node_gesture(actor, command)).await
    }

    async fn retry_node_gesture(self: &Arc<Self>, actor: &Actor, command: RetryNode) -> Response {
        let question = on_node("retry", &command.run_id, &command.node_id);
        if let Err(denied) = self.authorize(actor, &question).await {
            return denied.into_response();
        }
        self.retry_node_authorized(command, OnEndedRun::Reopen)
            .await
    }

    /// The retry of a node, once its caller is authorized (a person, or a
    /// Runner provider that proved the loss of its Runner, ADR-0133). A new
    /// Affectation it asks is asked as the Run's creator, whoever its caller
    /// (CORE-528). `on_ended`: whether that caller re-opens a Run that ended.
    pub(crate) async fn retry_node_authorized(
        self: &Arc<Self>,
        command: RetryNode,
        on_ended: OnEndedRun,
    ) -> Response {
        let RetryNode {
            run_id,
            node_id,
            iter,
        } = command;
        let state = self;
        // The reset below waits for the one before it to end. Held by a Retry that
        // brings a container up, it would wait for minutes, then retry its node again.
        if state.rearming.holds(&run_id) {
            match load_projected(state, &run_id).await {
                Ok((_, run)) if needs_reopen(&run) => {
                    return Refusal::in_progress(&run_id).into_response();
                }
                Ok(_) => {}
                Err(refusal) => return *refusal,
            }
        }
        // To the end: nothing else advances the Run meanwhile.
        let reset = state.begin_reset(&run_id).await;

        let (events, run_state) = match load_projected(state, &run_id).await {
            Ok(loaded) => loaded,
            Err(refusal) => return *refusal,
        };

        if let Some(refusal) = unknown_node(state, &run_state, &node_id) {
            return refusal;
        }

        // ADR-0133: « Relaunch node » of a node whose provided Runner was lost
        // resumes its conversation on its new Runner when the daemon holds it.
        let (run, node) = (&run_id, &node_id);
        let resumed =
            super::commands::retry_as_resume(state.clone(), run, node, iter, on_ended).await;
        if let Some(resumed) = resumed {
            return resumed;
        }

        // Kept from BEFORE any invalidation OR re-open: both the self-invalidation below
        // and the re-open's interrupted-node drop remove the node from the projection, so
        // re-deriving its lap afterwards would read 1 and collide branch names.
        let ended = run_state.clone();

        // A retry on a terminal (or incident-parked) Run re-opens it: the human's retry
        // IS the re-open gesture (ADR-0009 amended). The probes below read the Run as
        // re-opened; the re-open itself is written once they all passed, so a refused
        // retry leaves an ended Run ended.
        let run_state = preview_reopen(&events, run_state);

        // HEAD PROBE 1 — run-liveness. The FIRST gesture: a refusal here leaves ZERO side
        // effects. The iter feeds the refusal template only, so a pre-parse one is
        // fine.
        if let Some(reason) = transition_guard::retry_run_precondition(
            &run_state,
            &node_id,
            ended.nodes.get(&node_id).map_or(1, |ns| ns.iter) + 1,
        ) {
            let refusal = retry_verdict::RetryRefusal::RetryRejected {
                message: reason.to_string(),
                session_killed: false,
            };
            info!(
                "node_retry refused for {node_id} in run {run_id}: {}",
                refusal.reason()
            );
            return crate::adapters::http::verdicts::retry_response(
                &retry_verdict::RetryVerdict::Refused(refusal),
            );
        }

        // HEAD PROBE 2 — the sandbox precondition, also before any side effect: a
        // not-`ready` container would make the spawn `docker exec` into a name that does
        // not exist yet. Re-checked inside `spawn_node`.
        if let Some(reason) = run_state.sandbox_spawn_block() {
            let refusal = retry_verdict::RetryRefusal::SandboxPrepNotReady {
                message: reason,
                session_killed: false,
            };
            info!(
                "node_retry deferred for {node_id} in run {run_id}: {}",
                refusal.reason()
            );
            return crate::adapters::http::verdicts::retry_response(
                &retry_verdict::RetryVerdict::Refused(refusal),
            );
        }

        let repo_root = crate::application::paths::effective_repo_root(state, &run_state);
        let pipeline_path = crate::application::paths::resolve_run_pipeline_path(state, &run_state);
        let yaml = match std::fs::read_to_string(&pipeline_path) {
            Ok(yaml) => yaml,
            Err(e) => {
                error!(
                    "node_retry for {node_id} in run {run_id}: cannot read pipeline {}: {e}",
                    pipeline_path.display()
                );
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({
                        "error": "cannot read pipeline",
                        "path": pipeline_path.display().to_string(),
                        "reason": e.to_string(),
                    })),
                )
                    .into_response();
            }
        };
        let Ok(parse_result) = pipeline::parse_pipeline(&yaml) else {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "cannot parse pipeline" })),
            )
                .into_response();
        };
        let pipeline_def = parse_result.pipeline;

        // HEAD PROBE 3 — the target must be in the Run's pipeline snapshot, since
        // `spawn_node` needs the `NodeDef`. Also pre-side-effect, so an unknown id is a
        // clean refusal, never a session killed for nothing.
        let Some(node) = pipeline_def.nodes.iter().find(|n| n.id == node_id).cloned() else {
            let refusal = retry_verdict::RetryRefusal::NodeNotFound {
                node_id: node_id.clone(),
            };
            info!("node_retry refused in run {run_id}: {}", refusal.reason());
            return crate::adapters::http::verdicts::retry_response(
                &retry_verdict::RetryVerdict::Refused(refusal),
            );
        };

        // HEAD PROBE 4: the lap it replays exists. An item is never made up, and a
        // Retry on another one than asked is refused rather than done.
        let target = match RetryTarget::resolve(&pipeline_def, &ended, &node_id, iter) {
            Ok(target) => target,
            Err(message) => {
                info!("node_retry refused for {node_id} in run {run_id}: {message}");
                return crate::adapters::http::verdicts::retry_response(
                    &retry_verdict::RetryVerdict::rejected_untouched(message),
                );
            }
        };

        // CORE-388: a Run whose Runner was lost moves to the Runner of a new
        // Affectation before its retry starts anything, once nothing else can refuse it.
        if let Err(message) = Box::pin(state.relaunch_elsewhere(&run_id)).await {
            return crate::adapters::http::verdicts::retry_response(
                &retry_verdict::RetryVerdict::rejected_untouched(message),
            );
        }

        // The container of an ended Run, then the re-open the probes assumed, asked of
        // the log as it reads now: the move to another Runner takes a while.
        let as_projected = match load_projected(state, &run_id).await {
            Ok((_, run)) => run,
            Err(refusal) => return *refusal,
        };
        let rearmed = match rearm_as(state, as_projected, on_ended).await {
            Ok(rearmed) => rearmed,
            Err(refused) => return refused.into_response(),
        };

        // FROM HERE ON THERE ARE SIDE EFFECTS: the Run is provably live, the sandbox is
        // ready, and the target exists. No longer the request's own: it goes to its end.
        let respawn = Respawn {
            run_id,
            node,
            target,
            pipeline: pipeline_def,
            pipeline_path,
            repo_root,
            events,
            run_state,
            rearmed,
            on_ended,
            reset,
        };
        respawn.run_apart(state).await
    }
}
