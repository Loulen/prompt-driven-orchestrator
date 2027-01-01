//! The two gestures that set a Run going again: resume and reopen.

use super::reeval::wait_if_at_rest;
use super::relaunch_dead::relaunch_dead_nodes;
use super::*;
use crate::domain::run_stall::has_failure;

/// API 0.46: a Run stopped while it waited for a Runner never had one; driven
/// again in place, it would start on the embedded Runner behind its provider's
/// back. `409`: retry it whole (`retry_all`), which asks for an Affectation.
fn never_had_a_runner(run_id: &str, events: &[event::Event]) -> Option<Response> {
    crate::application::run_queue::never_left_queue(events).then(|| {
        (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "never_had_a_runner",
                "message": format!(
                    "run {run_id} never got to its Runner (stopped while it waited for one, \
                     or while it was prepared there, or its preparation failed): nothing of it \
                     ever started. Retry it whole instead."
                ),
            })),
        )
            .into_response()
    })
}

pub(super) async fn resume_run(state: Arc<Runs>, run_id: String) -> Response {
    let (events, run_state) = match load_projected(&state, &run_id).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };
    if let Some(refused) = never_had_a_runner(&run_id, &events) {
        return refused;
    }
    // ADR-0133: « Resume » a Run set aside brings it back on a Runner.
    if run_state.status.is_live() && run_state.affectation.set_aside.is_some() {
        let paused = run_state.status == state::RunStatus::Paused;
        return Box::pin(state.resume_gesture(&run_id, paused)).await;
    }

    if state.resumes_a_cut_creation(&events, &run_state) {
        return resume_cut_creation(&state, &run_state).await;
    }

    // Before anything is written: a resume its container refuses leaves the Run
    // as it was.
    let rearmed = match rearm_sandbox(&state, run_state).await {
        Ok(rearmed) => rearmed,
        Err(refused) => return refused.into_response(),
    };

    let before = Standing::of(&rearmed.run_state);

    match rearmed.run_state.status {
        state::RunStatus::Paused => {
            if let Err(failed) = append_resumed(&state, &run_id).await {
                return *failed;
            }
        }
        state::RunStatus::Halted | state::RunStatus::Failed => {
            if let Err(e) = append_reopen(&state, &rearmed.run_state, "resume_run").await {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": format!("error: {e}") })),
                )
                    .into_response();
            }
        }
        _ => {}
    }

    // A resumable run re-drives the git merge in its pipeline worktree; kill
    // any open shell so its uncommitted edits can't race it. Refusing with a
    // 409 would deadlock: a shell only dies on archive, itself reachable only
    // from a terminal state.
    state
        .runner()
        .kill_session(&pdo_session::domain::names::shell_session_name(&run_id));

    rearmed.mark_ready(&state).await;

    let summary = re_evaluate_after_resume(&state, &run_id).await;
    let summary = drive_after_reopen(&state, &run_id, summary).await;
    wait_behind_a_failure(&state, &run_id, &summary).await;

    info!("resume_run: run {run_id}");
    summary.answer(&state, &run_id, &before).await
}

async fn append_resumed(state: &Runs, run_id: &str) -> Result<(), Box<Response>> {
    let resume_event = event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::RunResumed,
        node_id: None,
        iter: None,
        payload: None,
    };
    let appended = append_event(state, &resume_event).await;
    appended.map(|_| ()).map_err(|e| {
        let why = Json(serde_json::json!({ "error": format!("error: {e}") }));
        Box::new((StatusCode::INTERNAL_SERVER_ERROR, why).into_response())
    })
}

/// Resume a Run whose creation the last stop cut (CORE-776): its creation is
/// finished first, the extensions told and its Affectation asked.
async fn resume_cut_creation(state: &Arc<Runs>, run: &state::RunState) -> Response {
    let before = Standing::of(run);
    if run.status == state::RunStatus::Paused {
        if let Err(failed) = append_resumed(state, &run.run_id).await {
            return *failed;
        }
    }
    state.finish_when_free(&run.run_id);
    let summary = ReEvalSummary {
        skipped: vec!["its creation goes on, then its first nodes start".to_string()],
        ..Default::default()
    };
    summary.answer(state, &run.run_id, &before).await
}

/// The readiness tick after a resume or a reopen re-evaluated the edges of
/// the completed nodes: it spawns what no edge reaches — a dropped
/// `interrupted`/`stopped` node fed by `Start` only — and runs what a
/// completion during a pause skipped (the auto-skip sweep, pending loop seeds,
/// the completion gate). A no-op once the re-evaluation ended the Run. Returns
/// `summary` with what the tick launched, so the answer names it.
pub(super) async fn drive_after_reopen(
    state: &Runs,
    run_id: &str,
    mut summary: ReEvalSummary,
) -> ReEvalSummary {
    if summary.terminal.is_none() {
        // Boxed: the advance tick is a large future, and inlined into every
        // command handler it overflows the stack of a debug build.
        let launches = Box::pin(
            crate::application::scheduler::node_completion::spawn_ready_after_event(state, run_id),
        )
        .await;
        for launch in launches {
            summary.record_spawn(&launch.node_id, launch.iter, launch.outcome);
        }
    }
    summary
}

/// Neither gesture starts a failed node again: with nothing else to run, the Run
/// waits for its user behind it at once. Without one, a Run re-opened with
/// nothing left to do stays open for what its user starts next.
async fn wait_behind_a_failure(state: &Runs, run_id: &str, summary: &ReEvalSummary) {
    let run = reload_run_state(state, run_id).await;
    if run.is_some_and(|(_, run)| has_failure(&run)) {
        wait_if_at_rest(state, run_id, summary).await;
    }
}

/// The `409` of a Run `reopen_run` has nothing to re-open in.
///
/// Re-openable = any terminal Run, or an incident-parked `AwaitingUser`. An
/// interactive `AwaitingUser` and a cleanly `Running`/`Paused` Run are refused
/// loudly: reopen never overrides a node's user wait, and a live Run needs no
/// re-projection.
fn not_reopenable(run_state: &state::RunState) -> Option<Response> {
    let reopenable = run_state.status.is_terminal()
        && run_state.status != state::RunStatus::Archived
        || (run_state.status == state::RunStatus::AwaitingUser
            && run_state.awaiting_reason.is_some());
    (!reopenable).then(|| {
        (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "not_reopenable",
                "message": format!(
                    "run {} is {:?}: reopen_run only re-opens a terminal \
                     or incident-parked run",
                    run_state.run_id, run_state.status
                ),
            })),
        )
            .into_response()
    })
}

pub(super) async fn reopen_run(state: Arc<Runs>, run_id: String) -> Response {
    let (events, run_state) = match load_projected(&state, &run_id).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };
    if let Some(refused) = never_had_a_runner(&run_id, &events) {
        return refused;
    }

    if let Some(refused) = not_reopenable(&run_state) {
        return refused;
    }
    // Before anything is written, as in `resume_run`. The Run may have been
    // driven again meanwhile: whether it re-opens is asked again.
    let mut rearmed = match rearm_sandbox(&state, run_state).await {
        Ok(rearmed) => rearmed,
        Err(refused) => return refused.into_response(),
    };
    // The pass that parked the Run may still be writing its skips: read whole.
    drop(state.begin_reset(&run_id).await);
    rearmed.run_state = match load_projected(&state, &run_id).await {
        Ok((_, now)) => now,
        Err(refusal) => {
            rearmed.settle().await;
            return *refusal;
        }
    };
    if let Some(refused) = not_reopenable(&rearmed.run_state) {
        rearmed.settle().await;
        return refused;
    }

    let before = Standing::of(&rearmed.run_state);

    // On a finished Run the projection lifts it to `Running`, freezes the
    // satisfied `(node, iter)` and drops interrupted nodes so they re-drive; the
    // terminal label stays in the log. On a Run parked by a dead session it
    // changes nothing: `relaunch_dead_nodes` starts those nodes, below.
    if let Err(e) = append_reopen(&state, &rearmed.run_state, "reopen_run").await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("error: {e}") })),
        )
            .into_response();
    }

    // Kill any open shell before the re-drive re-arms the merge.
    state
        .runner()
        .kill_session(&pdo_session::domain::names::shell_session_name(&run_id));

    rearmed.mark_ready(&state).await;

    let relaunched = Box::pin(relaunch_dead_nodes(&state, &run_id)).await;
    let summary = re_evaluate_after(&state, &run_id, relaunched).await;
    let summary = drive_after_reopen(&state, &run_id, summary).await;
    wait_behind_a_failure(&state, &run_id, &summary).await;

    info!("reopen_run: run {run_id}");
    summary.answer(&state, &run_id, &before).await
}
