//! The commands that give laps, or a cap, to a loop closed by `end_region`.

use super::*;

/// Is `region_id` a loop closed by hand? More laps start nothing there: the
/// command is kept, for a Retry that opens the loop again, and the Run stays as
/// it is.
pub(super) fn is_closed(
    pipeline: Option<&pipeline::PipelineDef>,
    run_state: &state::RunState,
    region_id: &str,
) -> bool {
    pipeline.is_some_and(|p| scheduler::is_closed_loop(p, run_state, region_id))
}

/// The answer of a command that gave laps, or a cap, to the closed loop `region_id`.
pub(super) async fn answer_closed(
    state: &Runs,
    run_id: &str,
    pipeline: &pipeline::PipelineDef,
    region_id: &str,
    before: &Standing,
) -> Response {
    let mut summary = ReEvalSummary::default();
    if let Some((events, run)) = reload_run_state(state, run_id).await {
        let vars = resolve_run_variables(pipeline, &events);
        let artifacts_dir = run_artifacts_dir(state, &run);
        let fields = resolve_completed_frontmatter(pipeline, &run, &artifacts_dir);
        let why = scheduler::closed_loop_reason(pipeline, &run, region_id, &fields, &vars);
        summary.skipped.push(why);
    }
    summary.answer(state, run_id, before).await
}
