//! The commands on the Run itself: pause, rename, and the artifact the Manager
//! injects into its blackboard. Resume and reopen are in [`super::resume`].

use super::*;

pub(super) async fn pause_run(state: Arc<Runs>, run_id: String) -> Response {
    let found = match pause_if_running(&state, &run_id).await {
        Ok(found) => found,
        Err(resp) => return *resp,
    };
    if !may_pause(&found.status) {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": format!("cannot pause run in {:?} state", found.status)
            })),
        )
            .into_response();
    }

    info!("pause_run: run {run_id}");
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

fn may_pause(status: &state::RunStatus) -> bool {
    matches!(
        status,
        state::RunStatus::Running | state::RunStatus::AwaitingUser
    )
}

/// Pause the Run if it runs or awaits its user, and return it as it was found.
/// Read and written with its end held back: the scheduler either ended the Run
/// before, and nothing is written, or ends it after the resume (CORE-678).
pub(super) async fn pause_if_running(
    state: &Runs,
    run_id: &str,
) -> Result<state::RunState, Box<Response>> {
    let _end_held_back = state.hold_pause().await;
    let (_, run_state) = load_projected(state, run_id).await?;
    if may_pause(&run_state.status) {
        let pause_event = event::Event {
            id: None,
            run_id: run_id.to_string(),
            ts: pdo_kernel::clock::now_iso(),
            kind: event::EventKind::RunPaused,
            node_id: None,
            iter: None,
            payload: None,
        };
        append_event(state, &pause_event).await.map_err(|e| {
            Box::new(
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": format!("error: {e}") })),
                )
                    .into_response(),
            )
        })?;
    }
    Ok(run_state)
}

/// Write `content` at `requested` in the Run's blackboard: the error to answer
/// when it cannot be.
fn deposit(
    worktree_dir: &std::path::Path,
    requested: &std::path::Path,
    content: &str,
) -> Result<(), String> {
    let full_path = worktree_dir.join(".pdo").join("artifacts").join(requested);
    if let Some(parent) = full_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("failed to create dir: {e}"))?;
    }
    std::fs::write(&full_path, content).map_err(|e| format!("failed to write artifact: {e}"))?;
    // A provided Runner only fills what it is missing: the next seed must
    // replace its copy with this one (CORE-503).
    pdo_workspace::adapters::fs::injected_ledger::record(worktree_dir, requested)
        .map_err(|e| format!("failed to record the injection: {e:#}"))
}

pub(super) async fn inject_artifact(
    state: Arc<Runs>,
    run_id: String,
    path: String,
    content: String,
) -> Response {
    // `path` is already proven relative and `..`-free by the parse.
    let requested = std::path::Path::new(&path);

    let (_, run_state) = match load_projected(&state, &run_id).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };
    let worktree_dir = crate::application::paths::run_worktree(&state, &run_state);
    // Before the file, as before any event.
    let rearmed = match rearm_to_reopen(&state, run_state).await {
        Ok(rearmed) => rearmed,
        Err(refused) => return refused.into_response(),
    };
    if let Err(error) = deposit(&worktree_dir, requested, &content) {
        rearmed.settle().await;
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": error })),
        )
            .into_response();
    }

    let cmd_event = event::Event {
        id: None,
        run_id: run_id.clone(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::CommandIssued,
        node_id: None,
        iter: None,
        payload: Some(serde_json::json!({
            "command": "inject_artifact",
            "path": path,
        })),
    };
    if let Err(e) = append_event(&state, &cmd_event).await {
        rearmed.settle().await;
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("error: {e}") })),
        )
            .into_response();
    }

    // Injecting the artifact a parked node was waiting on embeds the re-open,
    // so the freshly-provided output unblocks the downstream in one
    // round-trip. A live Run is left to its own tick.
    let parked = rearmed.run_state.status == state::RunStatus::AwaitingUser
        && rearmed.run_state.awaiting_reason.is_some();
    if parked || crate::application::reopen::needs_reopen(&rearmed.run_state) {
        if let Err(e) = rearmed.reopen(&state).await {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("error: {e}") })),
            )
                .into_response();
        }
        re_evaluate_after_command(&state, &run_id).await;
    } else {
        rearmed.settle().await;
    }

    info!("inject_artifact: {path} in run {run_id}");
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

pub(super) async fn rename_run(state: Arc<Runs>, run_id: String, new_name: String) -> Response {
    let rename_event = event::Event {
        id: None,
        run_id: run_id.clone(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::RunRenamed,
        node_id: None,
        iter: None,
        payload: Some(serde_json::json!({ "name": new_name })),
    };
    if let Err(e) = append_event(&state, &rename_event).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("error: {e}") })),
        )
            .into_response();
    }

    info!("rename_run: run {run_id} renamed to {:?}", new_name);
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}
