//! The part of a Retry that changes its Run, once nothing can refuse it: the
//! re-open, the reset, then the launch of the node ([`super::retry_node`]
//! probes before it).

use std::path::PathBuf;
use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use pdo_pipeline::domain::pipeline::{NodeDef, PipelineDef};
use tokio::sync::OwnedRwLockWriteGuard;
use tracing::{error, info};

use crate::application::events::{append_event, load_events, reload_run_state};
use crate::application::gesture;
use crate::application::node::{primitives as node_primitives, spawn as node_spawn};
use crate::application::rearm_sandbox::Rearmed;
use crate::application::reopen::OnEndedRun;
use crate::application::retry_reset::RetryReset;
use crate::application::scheduler::frontmatter::resolve_run_variables;
use crate::application::scheduler::node_completion::retry_waiting_nodes;
use crate::application::{retry_relap, retry_stops};
use crate::domain::event::Event;
use crate::domain::retry_target::RetryTarget;
use crate::domain::{retry_verdict, state};
use crate::Runs;

/// A Retry every probe let through.
pub(super) struct Respawn {
    pub run_id: String,
    /// The node retried, in the Run's pipeline.
    pub node: NodeDef,
    pub target: RetryTarget,
    pub pipeline: PipelineDef,
    pub pipeline_path: PathBuf,
    pub repo_root: PathBuf,
    /// The log the probes read.
    pub events: Vec<Event>,
    /// The Run of that log, as re-opened.
    pub run_state: state::RunState,
    pub rearmed: Rearmed,
    pub on_ended: OnEndedRun,
    /// Held to the launch: nothing else advances the Run meanwhile.
    pub reset: OwnedRwLockWriteGuard<()>,
}

impl Respawn {
    /// Carry the Retry out, on a task of its own that is still its gesture's.
    /// The server drops a request with its client (a page closed or reloaded):
    /// cut between the reset and the launch, the node would be left pending in
    /// a Run that nothing drives.
    pub async fn run_apart(self, state: &Arc<Runs>) -> Response {
        let state = state.clone();
        tokio::spawn(gesture::carried(self.carry_out(state)))
            .await
            .unwrap_or_else(|e| {
                (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}")).into_response()
            })
    }

    async fn carry_out(self, state: Arc<Runs>) -> Response {
        let Self {
            run_id,
            node,
            target,
            pipeline,
            pipeline_path,
            repo_root,
            events,
            run_state,
            rearmed,
            on_ended,
            reset,
        } = self;
        let state = &state;
        let node_id = node.id.clone();
        let worktree_dir = crate::application::paths::run_worktree(state, &run_state);
        let artifacts_dir = worktree_dir.join(".pdo").join("artifacts");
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
        } = RetryReset::of(&pipeline, &run_state, &events, &node_id, target.lap);
        // Everything the Retry resets stops before it is reset.
        retry_stops::stop_sessions(state, &run_id, &sessions).await;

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

        retry_relap::open_next_laps(state, &run_id, &relap).await;

        // Reload so `resolve_run_variables` sees the invalidated state. `spawn_node`
        // re-projects internally for its guard/cap, but not for these variables.
        let events = match load_events(state, &run_id).await {
            Ok(e) => e,
            Err(e) => {
                return (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}")).into_response();
            }
        };
        let resolved_vars = resolve_run_variables(&pipeline, &events);

        // Route the (re)spawn through the reference primitive: every guarantee
        // `force_spawn_node` re-codes by hand is carried here.
        let spawn_ctx = node_spawn::SpawnContext {
            pipeline: &pipeline,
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
