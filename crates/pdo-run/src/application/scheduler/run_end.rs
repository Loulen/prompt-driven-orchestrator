//! The end of a Run at `End`: `RunCompleted`, or `RunHalted` for an edge with a
//! `reason:`.
//!
//! Both are decided on the log as it is now and written under the admission
//! lock, which every launch holds until its `NodeStarted` is in the log
//! (`node::spawn::reserve`): a launch is either there for the end to see, or
//! refused because the Run is over. Two passes that end the Run at once write
//! one end, the first (CORE-665).

use tracing::error;

use crate::application::events::{emit_run_event, reload_run_state};
use crate::application::node::spawn::SpawnContext;
use crate::application::node::stop_at_work::{reap_stopped, record_stops, stop_nodes_at_work};
use crate::application::scheduler::frontmatter::resolve_completed_frontmatter;
use crate::application::scheduler::interpreter::ActionOutcome;
use crate::application::scheduler::prune::append_auto_skips;
use crate::domain::event::EventKind;
use crate::domain::on_demand::started_nodes_alive;
use crate::domain::scheduler::unreachable_nodes;
use crate::domain::state::{RunState, RunStatus};
use crate::Runs;

/// Why a node was stopped by the halt of its Run.
const RUN_HALTED: &str = "the Run halted while this node was at work";

/// Halt the Run on `message`. The halt waits for no sibling (ADR-0006): what is
/// at work is stopped first, or the halted Run would show it `running` for
/// ever. A stop that cannot be recorded never holds the halt back. The branches
/// not taken end `Skipped`, as in [`complete`]; what a stopped node fed does
/// not: its branch was cut, not refused.
pub(super) async fn halt(state: &Runs, ctx: &SpawnContext<'_>, message: &str) -> ActionOutcome {
    let run_id = ctx.run_id;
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

    let launches_held = state.admission_lock.lock().await;
    let run = match still_to_end(state, ctx).await {
        Ok(run) => run,
        Err(outcome) => return outcome,
    };
    // What was launched meanwhile: its stop is recorded before the halt, its
    // session killed once launches may go on.
    let mut late = Vec::new();
    if let Some(run) = &run {
        if let Err(e) = record_stops(state, run, RUN_HALTED, &mut late).await {
            error!("run {run_id}: halted with a node left at work: {e:#}");
        }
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
    drop(launches_held);
    if let Some(run) = &run {
        reap_stopped(state, run, &late);
    }
    ActionOutcome::Halted {
        message: message.to_string(),
    }
}

/// Complete the Run. The branches it did not take (read off `run_state`, the
/// pass's snapshot) end `Skipped`, not pending: a completed Run says which of
/// its nodes will never run, and a skipped node keeps its ▶ (ADR-0086, « Forcer
/// un nœud skipped »).
pub(super) async fn complete(
    state: &Runs,
    ctx: &SpawnContext<'_>,
    run_state: &RunState,
) -> ActionOutcome {
    let _launches_held = state.admission_lock.lock().await;
    if let Err(outcome) = still_to_end(state, ctx).await {
        return outcome;
    }
    let skips = untaken_branches(ctx, run_state);
    append_auto_skips(state, ctx.run_id, ctx.pipeline, ctx.artifacts_dir, &skips).await;
    emit_run_event(state, ctx.run_id, EventKind::RunCompleted, None).await;
    ActionOutcome::Completed
}

/// The nodes of the branches `run` did not take, each with why.
fn untaken_branches(ctx: &SpawnContext<'_>, run: &RunState) -> Vec<(String, String)> {
    let frontmatter = resolve_completed_frontmatter(ctx.pipeline, run, ctx.artifacts_dir);
    unreachable_nodes(ctx.pipeline, run, &frontmatter, ctx.resolved_vars)
}

/// The Run as the log holds it now (`None`: unreadable, which holds no end
/// back), or why this pass does not end it: another one did, or the Run waits
/// for a node started since (ADR-0086), whose completion will end it.
async fn still_to_end(
    state: &Runs,
    ctx: &SpawnContext<'_>,
) -> Result<Option<RunState>, ActionOutcome> {
    let Some((_, run)) = reload_run_state(state, ctx.run_id).await else {
        return Ok(None);
    };
    if run.status == RunStatus::Halted {
        return Err(ActionOutcome::Halted {
            message: run.failure_reason.unwrap_or_default(),
        });
    }
    if run.status.is_terminal() {
        return Err(ActionOutcome::Completed);
    }
    if ctx.pipeline.wait_for_started_nodes && started_nodes_alive(&run) > 0 {
        return Err(ActionOutcome::Progressed);
    }
    Ok(Some(run))
}
