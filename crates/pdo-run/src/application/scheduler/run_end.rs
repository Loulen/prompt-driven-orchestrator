//! The normal end of a Run: `RunCompleted`, or `RunHalted` for an edge into
//! `End` with a `reason:`. The end one of its nodes asks for: `RunFailed`
//! (`pdo fail`) or `RunSkipped` (`pdo skip`). And their opposite, the park of a
//! Run whose routing reaches no `End`.
//!
//! All are decided on the log as it is now and written under the admission
//! lock, which every launch holds until its `NodeStarted` is in the log
//! (`node::spawn::reserve`): a launch is either there for the end to see, or
//! refused because the Run is over. Two passes that end the Run at once write
//! one end, the first (CORE-665). A Run paused or parked meanwhile does not
//! end, and a Run that ended is not parked (CORE-678). An end also holds the
//! pauses back (`Runs::hold_end`): a pause is there for it to see, or refused.
//!
//! What still works when the Run ends is stopped, on the log before the end, or
//! the Run that is over would show it `running` for ever (CORE-720).
//!
//! The end a node asked for comes before the normal one: whichever pass ends the
//! Run first writes it (`domain::asked_end`).
//!
//! The locks are not reentrant: never call these while holding one.

use tracing::{error, info};

use crate::application::events::{
    append_event, emit_loop_action, emit_run_event, loop_iter_started, reload_run_state,
};
use crate::application::node::spawn::SpawnContext;
use crate::application::node::stop_at_work::{freeze_at_work, stop_nodes_at_work};
use crate::application::reopen::take_back_skips;
use crate::application::scheduler::advance::should_complete_run;
use crate::application::scheduler::frontmatter::resolve_completed_frontmatter;
use crate::application::scheduler::held_end::HeldEnd;
use crate::application::scheduler::interpreter::ActionOutcome;
use crate::application::scheduler::prune::append_auto_skips;
use crate::domain::asked_end::{asked_end, AskedEnd};
use crate::domain::event::EventKind;
use crate::domain::on_demand::started_nodes_alive;
use crate::domain::projection::interrupt_payload;
use crate::domain::scheduler::{
    end_is_dead, reopened_by_a_lap, unreachable_nodes, waits_with_its_loop, SchedulerAction,
};
use crate::domain::state::{RunState, RunStatus};
use crate::Runs;

/// Why a node was stopped by the halt of its Run.
const RUN_HALTED: &str = "the Run halted while this node was at work";

/// End the Run as its node says, unless it ended meanwhile, or is paused: the
/// end is then read off the log on the resume ([`end_if_asked`]).
pub(crate) async fn end_by_node(state: &Runs, run_id: &str, end: &AskedEnd) {
    freeze_before_asked_end(state, run_id).await;
    let mut held = HeldEnd::hold(state).await;
    match reload_run_state(state, run_id).await.map(|(_, run)| run) {
        Some(run) if !may_end(&run) => {
            info!("run {run_id} is {:?}: not ended by its node", run.status);
        }
        _ => {
            held.write(run_id, end.event_kind(), Some(end.payload()))
                .await;
        }
    }
    held.release();
}

/// End the Run if one of its nodes asked for it and it is still to do. Returns
/// the end written.
pub(crate) async fn end_if_asked(state: &Runs, run_id: &str) -> Option<AskedEnd> {
    freeze_before_asked_end(state, run_id).await;
    let mut held = HeldEnd::hold(state).await;
    let end = write_asked_end(&mut held, run_id).await;
    held.release();
    end
}

/// [`freeze_at_work`], if the Run is about to end as one of its nodes asked.
async fn freeze_before_asked_end(state: &Runs, run_id: &str) {
    if let Some((events, run)) = reload_run_state(state, run_id).await {
        if may_end(&run) && asked_end(&events).is_some() {
            freeze_at_work(state, &run);
        }
    }
}

/// [`end_if_asked`], under `hold_end`.
async fn write_asked_end(held: &mut HeldEnd<'_>, run_id: &str) -> Option<AskedEnd> {
    let (events, run) = reload_run_state(held.state, run_id).await?;
    let end = asked_end(&events).filter(|_| may_end(&run))?;
    held.write(run_id, end.event_kind(), Some(end.payload()))
        .await
        .then_some(end)
}

/// Neither over nor paused.
fn may_end(run: &RunState) -> bool {
    run.status.is_live() && run.status != RunStatus::Paused
}

/// Halt the Run on `message`. The halt waits for no sibling (ADR-0006): what is
/// at work is stopped first, or the halted Run would show it `running` for
/// ever. A stop that cannot be recorded never holds the halt back. The branches
/// not taken end `Skipped`, as in [`complete`]; what a stopped node fed does
/// not: its branch was cut, not refused.
pub(super) async fn halt(state: &Runs, ctx: &SpawnContext<'_>, message: &str) -> ActionOutcome {
    let run_id = ctx.run_id;
    if end_if_asked(state, run_id).await.is_some() {
        return ActionOutcome::Completed;
    }
    // Off the lock: on a provided Runner, a kill waits for a launch in progress.
    let run = match still_to_end(state, ctx).await {
        Ok(run) => run,
        Err(outcome) => return outcome,
    };
    // Judged before the stops: a loop cut mid-lap no longer reads as at work,
    // and what it feeds would pass for a branch not taken.
    let mut skips = Vec::new();
    if let Some(run) = &run {
        skips = untaken_branches(ctx, run);
        if let Err(e) = stop_nodes_at_work(state, run, RUN_HALTED).await {
            error!("run {run_id}: halted with a node left at work: {e:#}");
        }
    }

    let mut held = HeldEnd::hold(state).await;
    let run = match still_to_end(state, ctx).await {
        Ok(run) => run,
        Err(outcome) => return outcome,
    };
    // What was launched meanwhile: its stop is recorded before the halt, its
    // session killed once launches may go on.
    if let Some(run) = &run {
        held.stop_at_work(run, RUN_HALTED).await;
        // Judged again: a ▶ or a Retry may have launched one of them since, or
        // what feeds it, and another pass may have skipped it.
        let still_untaken = untaken_branches(ctx, run);
        skips.retain(|(node_id, _)| still_untaken.iter().any(|(id, _)| id == node_id));
        append_auto_skips(state, run_id, ctx.pipeline, ctx.artifacts_dir, &skips).await;
    }
    emit_run_event(
        state,
        run_id,
        EventKind::RunHalted,
        Some(serde_json::json!({ "message": message })),
    )
    .await;
    held.release();
    ActionOutcome::Halted {
        message: message.to_string(),
    }
}

/// Complete the Run. The branches it did not take (read off `run_state`, the
/// pass's snapshot) end `Skipped`, not pending: a completed Run says which of
/// its nodes will never run, and a skipped node keeps its ▶ (ADR-0086, « Forcer
/// un nœud skipped »). What a stopped node fed does not, as in [`halt`].
pub(super) async fn complete(
    state: &Runs,
    ctx: &SpawnContext<'_>,
    run_state: &RunState,
) -> ActionOutcome {
    freeze_at_work(state, run_state);
    let mut held = HeldEnd::hold(state).await;
    let outcome = write_completion(&mut held, ctx, run_state).await;
    held.release();
    outcome
}

/// [`complete`], under `hold_end`.
async fn write_completion(
    held: &mut HeldEnd<'_>,
    ctx: &SpawnContext<'_>,
    run_state: &RunState,
) -> ActionOutcome {
    let state = held.state;
    if write_asked_end(held, ctx.run_id).await.is_some() {
        return ActionOutcome::Completed;
    }
    match still_to_end(state, ctx).await {
        // Parked since `run_state` was read: only the gesture that lifts the
        // park drives the Run on.
        Ok(Some(run)) if run.is_parked_by_routing() => return ActionOutcome::Progressed,
        Ok(_) => {}
        Err(outcome) => return outcome,
    }
    let skips = untaken_branches(ctx, run_state);
    append_auto_skips(state, ctx.run_id, ctx.pipeline, ctx.artifacts_dir, &skips).await;
    if held.write(ctx.run_id, EventKind::RunCompleted, None).await {
        ActionOutcome::Completed
    } else {
        ActionOutcome::Progressed
    }
}

/// Complete the Run if every node of `expected_node_ids` is done
/// ([`should_complete_run`]) on the log as it is now, or end it as one of them
/// asked. Returns whether it did. `run_state` is the pass's snapshot: a node
/// that is not expected may still work.
pub(super) async fn complete_if_done(
    state: &Runs,
    run_id: &str,
    run_state: &RunState,
    expected_node_ids: &[String],
    complete_when_awaiting_user: bool,
) -> bool {
    freeze_at_work(state, run_state);
    let mut held = HeldEnd::hold(state).await;
    let mut ended = write_asked_end(&mut held, run_id).await.is_some();
    if !ended {
        let run = reload_run_state(state, run_id).await.map(|(_, run)| run);
        let done = run.is_some_and(|run| {
            should_complete_run(&run, expected_node_ids, complete_when_awaiting_user)
        });
        if done {
            ended = held.write(run_id, EventKind::RunCompleted, None).await;
        }
    }
    held.release();
    ended
}

/// Why a Run is parked.
pub(super) struct Park<'a> {
    pub reason_code: &'a str,
    pub message: &'a str,
    /// The region a region park is about.
    pub region_id: Option<&'a str>,
    /// The node that found no way on.
    pub node_id: Option<&'a str>,
}

/// Park the Run `AwaitingUser`, never terminal (ADR-0049): its routing reaches
/// no `End`. Not if it ended meanwhile, and once for a same reason: the sweep's
/// pruning and the producer's routing can both find `End` dead.
///
/// Nor for a loop that another member sent to its next lap since `decided_on`,
/// the pass's snapshot: that lap runs, and the Run with it. A Run that waits for
/// a loop keeps that reason when a node that does not follow the loop finds no
/// way on, or a pruning decided before that wait ([`waits_with_its_loop`]).
///
/// Nor for want of a way to `End` when there is one now ([`end_is_dead`]): a lap
/// opened, a node started or a route was forced since `decided_on`.
///
/// The payload carries both a machine `reason_code` and a human `reason`
/// (#601), and the region a region park is about (`awaiting_region_id`).
pub(super) async fn park(
    state: &Runs,
    ctx: &SpawnContext<'_>,
    decided_on: &RunState,
    park: Park<'_>,
) -> ActionOutcome {
    let run_id = ctx.run_id;
    let Park {
        reason_code,
        message,
        region_id,
        node_id,
    } = park;
    let _launches_held = state.admission_lock.lock().await;
    let run = reload_run_state(state, run_id).await.map(|(_, run)| run);
    if let Some(ended) = run.as_ref().and_then(already_ended) {
        return ended;
    }
    let lap = |run: &RunState| Some(run.loop_states.get(region_id?)?.current_iter);
    if run.as_ref().is_some_and(|run| lap(run) > lap(decided_on)) {
        return ActionOutcome::Progressed;
    }
    if let Some(run) = run.as_ref().filter(|_| region_id.is_none()) {
        if waits_with_its_loop(ctx.pipeline, run, node_id) {
            return ActionOutcome::Interrupted {
                message: run.awaiting_reason.clone().unwrap_or_default(),
            };
        }
        let frontmatter = resolve_completed_frontmatter(ctx.pipeline, run, ctx.artifacts_dir);
        if !end_is_dead(ctx.pipeline, run, &frontmatter, ctx.resolved_vars) {
            return ActionOutcome::Progressed;
        }
    }
    let parked = run.is_some_and(|run| {
        run.is_parked_by_routing()
            && run.awaiting_reason_code.as_deref() == Some(reason_code)
            && run.awaiting_region_id.as_deref() == region_id
    });
    if !parked {
        let mut payload = interrupt_payload(reason_code, message);
        if let Some(region_id) = region_id {
            payload["region_id"] = serde_json::json!(region_id);
        }
        emit_run_event(state, run_id, EventKind::RunInterrupted, Some(payload)).await;
    }
    ActionOutcome::Interrupted {
        message: message.to_string(),
    }
}

/// Open the lap `action` starts in the loop `region_id`, unless another member of
/// that loop parked the Run since: the cost it read had reached the cap, and the
/// gesture that lifts the park opens the lap. Under the lock of [`park`]: one of
/// the two sees the other. A lap already open is not opened again: a member that
/// decides late would take the loop back. The nodes skipped behind the loop that
/// this lap may lead to again are reset with it ([`reopened_by_a_lap`]).
pub(super) async fn open_lap(
    state: &Runs,
    ctx: &SpawnContext<'_>,
    region_id: &str,
    action: &SchedulerAction,
) -> ActionOutcome {
    let run_id = ctx.run_id;
    let _parks_held = state.admission_lock.lock().await;
    let run = reload_run_state(state, run_id).await.map(|(_, run)| run);
    if let Some(run) = &run {
        if run.is_parked_by_routing() && run.awaiting_region_id.as_deref() == Some(region_id) {
            return ActionOutcome::Interrupted {
                message: run.awaiting_reason.clone().unwrap_or_default(),
            };
        }
        let is_region = ctx.pipeline.loops.iter().any(|r| r.id == region_id);
        let current = run.loop_states.get(region_id).map(|ls| ls.current_iter);
        let already_open = matches!(action, SchedulerAction::LoopIterStarted { iter, .. }
            if current >= Some(*iter));
        if is_region && already_open {
            return ActionOutcome::Progressed;
        }
    }
    if let (Some(run), SchedulerAction::LoopIterStarted { iter, max_iter, .. }) = (&run, action) {
        let fields = resolve_completed_frontmatter(ctx.pipeline, run, ctx.artifacts_dir);
        let vars = ctx.resolved_vars;
        let reopened = reopened_by_a_lap(ctx.pipeline, run, region_id, *iter, &fields, vars);
        let mut opened = loop_iter_started(run_id, region_id, *iter, *max_iter);
        take_back_skips(state, run, &reopened, &mut opened);
        if let Err(e) = append_event(state, &opened).await {
            error!("run {run_id}: lap {iter} of {region_id} not opened: {e:#}");
        }
    } else {
        emit_loop_action(state, run_id, action).await;
    }
    ActionOutcome::Progressed
}

/// The nodes of the branches `run` did not take, each with why.
fn untaken_branches(ctx: &SpawnContext<'_>, run: &RunState) -> Vec<(String, String)> {
    let frontmatter = resolve_completed_frontmatter(ctx.pipeline, run, ctx.artifacts_dir);
    unreachable_nodes(ctx.pipeline, run, &frontmatter, ctx.resolved_vars)
}

/// The Run as the log holds it now (`None`: unreadable, which holds no end
/// back), or why this pass does not end it: another one did, the Run is paused
/// (its resume evaluates the end again, a cancel halts it), or it waits for a
/// node started since (ADR-0086), whose completion will end it.
async fn still_to_end(
    state: &Runs,
    ctx: &SpawnContext<'_>,
) -> Result<Option<RunState>, ActionOutcome> {
    let Some((_, run)) = reload_run_state(state, ctx.run_id).await else {
        return Ok(None);
    };
    if let Some(ended) = already_ended(&run) {
        return Err(ended);
    }
    if run.status == RunStatus::Paused {
        return Err(ActionOutcome::Progressed);
    }
    if ctx.pipeline.wait_for_started_nodes && started_nodes_alive(&run) > 0 {
        return Err(ActionOutcome::Progressed);
    }
    Ok(Some(run))
}

/// How a Run that is over ended, for the driver to stop on.
fn already_ended(run: &RunState) -> Option<ActionOutcome> {
    if run.status == RunStatus::Halted {
        return Some(ActionOutcome::Halted {
            message: run.failure_reason.clone().unwrap_or_default(),
        });
    }
    run.status.is_terminal().then_some(ActionOutcome::Completed)
}
