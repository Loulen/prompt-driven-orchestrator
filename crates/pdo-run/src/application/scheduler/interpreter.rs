//! The single interpreter of `SchedulerAction` effects (#357).
//!
//! ADR-0009 splits scheduling into **decision** and **effect**. The pure
//! producers in `scheduler.rs` compute a `Vec<SchedulerAction>` without touching
//! the world; this module executes that list, exactly once, for the three drivers
//! (`handle_node_completion`, `re_evaluate_after_command`, the loop-seed match in
//! `run_advance::advance_run`) that used to copy it.
//!
//! - [`interpret`] runs ONE [`SchedulerAction`] as a linear sequence of Layer-2
//!   primitives. It NEVER re-enters the scheduler (no `advance_run` /
//!   `re_evaluate_after_command` / self call, no reload/re-projection — that stays
//!   in the drivers), so it is a convenience seam, not a fourth scheduling entry
//!   point.
//! - [`admit_spawn`] carries the sole divergence between the drivers as a typed
//!   argument ([`SpawnDedup`]) instead of a silently-desynchronised code copy.
//!
//! Don't unify the two policies onto `GuardSuperfluous`: the latent same-iter
//! double-spawn on the completion path (the `nonloop_node_respawned_per_loop_lap`
//! incident) is deliberately *frozen* behind [`SpawnDedup::InternalOnly`], and
//! fixing it is a behaviour change tracked as a separate follow-up.

use crate::domain::{event, projection};

use crate::application::events::emit_collection_action;
use crate::application::events::emit_loop_action;
use crate::application::events::emit_run_event;
use crate::application::node::spawn::{spawn_node, SpawnContext, SpawnDeps, SpawnOutcome};
use crate::application::scheduler::frontmatter::deposit_collection_items;
use crate::application::scheduler::frontmatter::passthrough_switch_artifact;
use crate::domain::scheduler::SchedulerAction;
use crate::domain::state::RunState;
use crate::domain::transition_guard;
use crate::Runs;

/// Whether to re-apply the scheduler-side spawn dedup
/// ([`transition_guard::spawn_superfluous`]) before executing a `Spawn`. This is
/// the ONLY behavioural divergence between the three drivers.
///
/// Don't rename this to `AdmissionPolicy`: "admission" already means the
/// *concurrent session cap* in this crate (`admission.rs`,
/// `SpawnDeps::admission_lock`, CONTEXT.md §749), a distinct concept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnDedup {
    /// Re-evaluation paths (`resume_run`, `extend_cycle`, region routes): reject
    /// a spawn whose node already has a live iteration (at any iter) or whose
    /// proposed iteration has already completed.
    GuardSuperfluous,
    /// Completion / advance / loop-seed paths: no scheduler-side dedup; the
    /// transition guard inside `spawn_node` is the only net (a same-iter-live
    /// spawn is a legal restart there).
    InternalOnly,
}

/// The pure decision of [`admit_spawn`]: let the `Spawn` proceed, or skip it
/// with a human-readable reason (fed into `ReEvalSummary.skipped`, ADR-0025).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpawnAdmission {
    Admit,
    Skip { reason: String },
}

/// PURE decision: should this `Spawn { node_id, iter }` proceed under `policy`?
/// No `Runs`, no IO, no async — this is the exact point where the two
/// policies diverge, so it carries the net test (`skip vs restart`).
pub fn admit_spawn(
    policy: SpawnDedup,
    run_state: &RunState,
    node_id: &str,
    iter: i64,
) -> SpawnAdmission {
    match policy {
        SpawnDedup::GuardSuperfluous => {
            match transition_guard::spawn_superfluous(run_state, node_id, iter) {
                Some(reason) => SpawnAdmission::Skip { reason },
                None => SpawnAdmission::Admit,
            }
        }
        SpawnDedup::InternalOnly => SpawnAdmission::Admit,
    }
}

/// What one [`SchedulerAction`] actually produced, so `re_evaluate_after_command`
/// can rebuild its `ReEvalSummary` (ADR-0025) and the fire-and-forget drivers
/// (`handle_node_completion`, `advance_run`) know when to stop dispatching.
///
/// Not `#[must_use]`: the fire-and-forget drivers intentionally drop
/// [`ActionOutcome::Spawned`].
pub enum ActionOutcome {
    /// An effect was emitted / routed / deposited (Switch, Loop*, Collection*,
    /// or a `Spawn` whose target node is absent from the pipeline): nothing for
    /// the caller to fold.
    Progressed,
    /// `spawn_node` ran; carries the raw [`SpawnOutcome`] for `record_spawn`.
    Spawned {
        node_id: String,
        iter: i64,
        outcome: SpawnOutcome,
    },
    /// `GuardSuperfluous` skipped the spawn before any effect. Never produced
    /// under [`SpawnDedup::InternalOnly`].
    SpawnSkipped { reason: String },
    /// `RunCompleted` was emitted — the driver must stop dispatching and return.
    Completed,
    /// `RunHalted` was emitted — the driver must stop dispatching and return.
    Halted { message: String },
    /// `RunInterrupted` was emitted for an `unrouted` convergence (ADR-0049) —
    /// the run is parked `AwaitingUser`, not terminal. The driver stops
    /// dispatching this pass (there is nothing left to route), exactly like
    /// `Halted`; a human reopens or routes it.
    Interrupted { message: String },
}

/// Interpret ONE [`SchedulerAction`], never re-entering the scheduler (ADR-0009).
///
/// `run_state` is the driver's per-pass snapshot (INV-2) and is *never* reloaded
/// or re-projected here. `source_iter` is consulted only by `SwitchRouted`
/// (INV-3). `emit_collection_action` runs *before* `deposit_collection_items`
/// (INV-7).
pub async fn interpret(
    state: &Runs,
    ctx: &SpawnContext<'_>,
    run_state: &RunState,
    policy: SpawnDedup,
    source_iter: i64,
    action: &SchedulerAction,
) -> ActionOutcome {
    let run_id = ctx.run_id;
    match action {
        SchedulerAction::Spawn { node_id, iter } => {
            match admit_spawn(policy, run_state, node_id, *iter) {
                SpawnAdmission::Skip { reason } => ActionOutcome::SpawnSkipped { reason },
                SpawnAdmission::Admit => {
                    // Same silent no-op as the drivers: a node absent from the
                    // pipeline is skipped without effect (nothing to record).
                    let Some(node) = ctx.pipeline.nodes.iter().find(|n| n.id == *node_id) else {
                        return ActionOutcome::Progressed;
                    };
                    let outcome = spawn_node(SpawnDeps::from_state(state), ctx, node, *iter).await;
                    ActionOutcome::Spawned {
                        node_id: node_id.clone(),
                        iter: *iter,
                        outcome,
                    }
                }
            }
        }
        SchedulerAction::Halt { message } => {
            // ADR-0086: the halt at `End` waits for the started nodes too.
            if ctx.pipeline.wait_for_started_nodes
                && crate::domain::on_demand::started_nodes_alive(run_state) > 0
            {
                return ActionOutcome::Progressed;
            }
            emit_run_event(
                state,
                run_id,
                event::EventKind::RunHalted,
                Some(serde_json::json!({ "message": message })),
            )
            .await;
            ActionOutcome::Halted {
                message: message.clone(),
            }
        }
        SchedulerAction::Interrupt {
            reason_code,
            message,
            region_id,
        } => {
            // Already parked for this very reason (the sweep's pruning and the
            // producer's routing can both find `End` dead): park once.
            if run_state.is_parked_by_routing()
                && run_state.awaiting_reason_code.as_deref() == Some(reason_code.as_str())
                && run_state.awaiting_region_id == *region_id
            {
                return ActionOutcome::Interrupted {
                    message: message.clone(),
                };
            }
            // ADR-0049: `unrouted` parks the run `AwaitingUser`, never terminal.
            // The payload carries both a machine `reason_code` and a human
            // `reason` (#601), the shape `run_event_reason{,_code}` reads into
            // `awaiting_reason{,_code}`.
            emit_run_event(
                state,
                run_id,
                event::EventKind::RunInterrupted,
                Some({
                    let mut payload = projection::interrupt_payload(reason_code, message);
                    // The region a region park is about (`awaiting_region_id`).
                    if let Some(region_id) = region_id {
                        payload["region_id"] = serde_json::json!(region_id);
                    }
                    payload
                }),
            )
            .await;
            ActionOutcome::Interrupted {
                message: message.clone(),
            }
        }
        SchedulerAction::Complete => {
            // A Run its routing parked (`unrouted`, an exhausted region) has no
            // branch reaching `End`: nothing ends it but the gesture that lifts
            // the park (`force_route`, a raised cap, a resume), which re-opens
            // it first.
            if run_state.is_parked_by_routing() {
                return ActionOutcome::Progressed;
            }
            // ADR-0086: a Run that waits for its started nodes stays `Running`
            // while one is alive; the last completion ends it.
            if ctx.pipeline.wait_for_started_nodes
                && crate::domain::on_demand::started_nodes_alive(run_state) > 0
            {
                return ActionOutcome::Progressed;
            }
            // The branches the Run did not take end `Skipped`, not pending: a
            // completed Run says which of its nodes will never run, and a
            // skipped node keeps its ▶ (ADR-0086, « Forcer un nœud skipped »).
            let frontmatter =
                crate::application::scheduler::frontmatter::resolve_completed_frontmatter(
                    ctx.pipeline,
                    run_state,
                    ctx.artifacts_dir,
                );
            let skips = crate::domain::scheduler::unreachable_nodes(
                ctx.pipeline,
                run_state,
                &frontmatter,
                ctx.resolved_vars,
            );
            crate::application::scheduler::prune::append_auto_skips(
                state,
                run_id,
                ctx.pipeline,
                ctx.artifacts_dir,
                &skips,
            )
            .await;
            emit_run_event(state, run_id, event::EventKind::RunCompleted, None).await;
            ActionOutcome::Completed
        }
        SchedulerAction::SwitchRouted {
            node_id,
            chosen_branch,
        } => {
            emit_run_event(
                state,
                run_id,
                event::EventKind::SwitchRouted,
                Some(serde_json::json!({
                    "node_id": node_id,
                    "chosen_branch": chosen_branch,
                })),
            )
            .await;
            passthrough_switch_artifact(ctx, node_id, chosen_branch, source_iter);
            ActionOutcome::Progressed
        }
        SchedulerAction::LoopIterStarted { .. }
        | SchedulerAction::LoopBreakReceived { .. }
        | SchedulerAction::LoopMaxReached { .. }
        | SchedulerAction::LoopDone { .. } => {
            emit_loop_action(state, run_id, action).await;
            ActionOutcome::Progressed
        }
        SchedulerAction::CollectionStarted { entry, items, .. } => {
            // INV-7: emit BEFORE depositing.
            emit_collection_action(state, run_id, action).await;
            deposit_collection_items(ctx.artifacts_dir, entry, items);
            ActionOutcome::Progressed
        }
        SchedulerAction::CollectionEmpty { .. } | SchedulerAction::CollectionDone { .. } => {
            emit_collection_action(state, run_id, action).await;
            ActionOutcome::Progressed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::journal::run;
    use pretty_assertions::assert_eq;

    /// Work evaluated again skips what already runs or ran; the completion of a node leaves the
    /// decision to the guard of the spawn itself, for which the same lap is a legal restart.
    #[test]
    fn which_spawns_are_superfluous() {
        let state = run("> run_started
> node_started live#2
> node_started done#1
> node_completed done#1");
        for (node, iter, again) in [
            ("fresh", 1, "admitted"),
            ("live", 2, "skipped"),
            ("live", 3, "skipped"),
            ("done", 1, "skipped"),
            ("done", 2, "admitted"),
        ] {
            let said = match admit_spawn(SpawnDedup::GuardSuperfluous, &state, node, iter) {
                SpawnAdmission::Admit => "admitted",
                SpawnAdmission::Skip { .. } => "skipped",
            };
            assert_eq!(said, again, "{node}#{iter}");
            let after_completion = admit_spawn(SpawnDedup::InternalOnly, &state, node, iter);
            assert_eq!(after_completion, SpawnAdmission::Admit, "{node}#{iter}");
        }
    }
}
