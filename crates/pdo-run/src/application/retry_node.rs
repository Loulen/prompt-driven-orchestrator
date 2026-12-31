//! `RetryNode`: the canvas's Retry button. What a retry would invalidate is
//! [`super::retry_preview`].

use std::sync::Arc;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use tracing::{error, info};

use crate::application::events::{append_event, load_events, load_projected, reload_run_state};
use crate::application::gesture;
use crate::application::node::{primitives as node_primitives, spawn as node_spawn};
use crate::application::node_known::unknown_node;
use crate::application::operations::on_node;
use crate::application::rearm_sandbox::{rearm_as, Refusal};
use crate::application::reopen::{needs_reopen, preview_reopen, OnEndedRun};
use crate::application::retry_reset::RetryReset;
use crate::application::scheduler::frontmatter::resolve_run_variables;
use crate::application::scheduler::node_completion::retry_waiting_nodes;
use crate::domain::retry_target::RetryTarget;
use crate::domain::state;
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
    /// 2. **Route the (re)spawn through [`node_spawn::spawn_node`]**, the reference
    ///    primitive (ADR-0009 addendum), not the legacy `node_primitives::start_node`,
    ///    so the transition guard, the sandbox precondition, the atomic admission cap and
    ///    the orphan-reap-on-abort all come for free.
    /// 3. **Map the [`node_spawn::SpawnOutcome`] truthfully** ([`retry_verdict`]) rather
    ///    than answering an unconditional `200`. The success body keeps the historical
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

        let worktree_dir = crate::application::paths::run_worktree(state, &run_state);
        let artifacts_dir = worktree_dir.join(".pdo").join("artifacts");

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
        // ready, and the target exists.
        if let Err(refused) = rearmed.reopen_as(state, on_ended).await {
            return refused.into_response();
        }

        // Retry is loop-aware, because a node's `iter` inside a region IS the lap index
        // (`RetryTarget`):
        //  ① a region member re-runs the SAME lap, never `current_iter + 1` — bumping it
        //     would forge a phantom lap and drag the region toward its `max_iter`;
        //  ② the downstream walk skips the region's re-entry edges (`RetryReset`), so it
        //     resets only the lap's forward slice, never an earlier member of the same lap
        //     whose output is already validated;
        //  ③ from lap 2 on, only this lap and the later ones are reset (`LapReset`): the
        //     laps before keep their files and are read again (CORE-643);
        //  ④ in a collection a lap is an item: it alone is reset and replayed, with the
        //     members after it on the same item (CORE-644);
        //  ⑤ a collection after the node is played again whole (CORE-722).
        let next_iter = target.start;
        let RetryReset {
            downstream,
            relap,
            lap,
            collections,
            sessions,
        } = RetryReset::of(&pipeline_def, &run_state, &events, &node_id, target.lap);
        // Everything the Retry resets stops before it is reset.
        super::retry_stops::stop_sessions(state, &run_id, &sessions).await;

        // The retried node first: its collection reads open again before what follows
        // it reads as not run.
        for (node_ids, keep_artifacts) in [
            (std::slice::from_ref(&node_id), &[][..]),
            (&downstream[..], &relap.keep_artifacts[..]),
        ] {
            let reset =
                node_primitives::invalidate_nodes(&node_primitives::InvalidateNodesParams {
                    run_id: &run_id,
                    node_ids,
                    artifacts_dir: &artifacts_dir,
                    keep_artifacts,
                    lap: lap.as_ref(),
                    collections: &collections,
                });
            for ev in &reset.events {
                if let Err(e) = append_event(state, ev).await {
                    error!("failed to append invalidation event: {e}");
                }
            }
        }

        super::retry_relap::open_next_laps(state, &run_id, &relap).await;

        // Reload so `resolve_run_variables` sees the invalidated state. `spawn_node`
        // re-projects internally for its guard/cap, but not for these variables.
        let events = match load_events(state, &run_id).await {
            Ok(e) => e,
            Err(e) => {
                return (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}")).into_response();
            }
        };
        let resolved_vars = resolve_run_variables(&pipeline_def, &events);

        // Route the (re)spawn through the reference primitive: every guarantee
        // `force_spawn_node` re-codes by hand is carried here.
        let spawn_ctx = node_spawn::SpawnContext {
            pipeline: &pipeline_def,
            run_id: &run_id,
            pipeline_path: &pipeline_path,
            worktree_dir: &worktree_dir,
            artifacts_dir: &artifacts_dir,
            resolved_vars: &resolved_vars,
            repo_root: &repo_root,
        };
        let outcome = node_spawn::spawn_node(
            node_spawn::SpawnDeps::from_state(state),
            &spawn_ctx,
            &node,
            next_iter,
        )
        .await;

        let verdict = match outcome {
            node_spawn::SpawnOutcome::Spawned {
                reused_sub_worktree,
                base_sha,
                interrupted_git_ops,
            } => retry_verdict::RetryVerdict::Spawned {
                node_id: node_id.clone(),
                iter: next_iter,
                invalidated: downstream,
                reused_sub_worktree,
                base_sha,
                interrupted_git_ops,
            },
            // A `NodeWaiting` was appended and `retry_waiting_nodes` genuinely re-drives
            // it: a 2xx, and NOT a noop (ADR-0037 §2).
            node_spawn::SpawnOutcome::Throttled => retry_verdict::RetryVerdict::Waiting {
                reason: format!(
                    "node {node_id} iter {next_iter} is queued behind the session cap: it will \
                 spawn when a slot frees — do not re-issue"
                ),
                invalidated: downstream,
            },
            // Both are races: the head probes passed, then `spawn_node` re-evaluated
            // against a fresher projection. A running node was stopped + invalidated
            // first, hence `session_killed`.
            node_spawn::SpawnOutcome::Deferred { reason } => retry_verdict::RetryVerdict::Refused(
                retry_verdict::RetryRefusal::SandboxPrepNotReady {
                    message: reason,
                    session_killed: true,
                },
            ),
            node_spawn::SpawnOutcome::Refused { reason } => {
                retry_verdict::RetryVerdict::Refused(retry_verdict::RetryRefusal::RetryRejected {
                    message: reason,
                    session_killed: true,
                })
            }
            // A breakdown, not a verdict → 500. `run_failed` is re-PROJECTED, never
            // guessed: the producers of `Failed` disagree on whether `RunFailed` is on the
            // log, and a 500 routes the CLI toward `pdo fail` — bad advice if it already is.
            node_spawn::SpawnOutcome::Failed { reason } => {
                let run_failed = reload_run_state(state, &run_id)
                    .await
                    .is_some_and(|(_, s)| s.status == state::RunStatus::Failed);
                retry_verdict::RetryVerdict::Broken {
                    message: reason,
                    run_failed,
                }
            }
        };

        info!("node_retry: {node_id} iter {next_iter} in run {run_id} -> {verdict:?}");
        drop(reset);
        // The Retry took back one slot at most.
        if !sessions.is_empty() {
            retry_waiting_nodes(state).await;
        }
        crate::adapters::http::verdicts::retry_response(&verdict)
    }
}
