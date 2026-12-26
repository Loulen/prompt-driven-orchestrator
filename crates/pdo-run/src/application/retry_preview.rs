//! What a retry of a node would invalidate, and the sessions it would end: the
//! Retry button's confirmation.

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use crate::application::events::load_events;
use crate::application::node::primitives::reset_paths;
use crate::application::node_known::unknown_node;
use crate::application::paths::effective_repo_root;
use crate::application::paths::resolve_pipeline_path;
use crate::application::paths::run_scoped_pipeline_path;
use crate::application::retry_reset::RetryReset;
use crate::domain::lap_reset::LapReset;
use crate::domain::projection;
use crate::domain::retry_target::RetryTarget;
use crate::domain::retry_verdict::RetryVerdict;
use crate::Runs;
use pdo_pipeline::domain::pipeline;

/// What a retry of `node_id` would invalidate, and the sessions it would end,
/// the retried node's own included (a read: it asks no authorization). `iter`
/// is the Retry's: one it would refuse is refused here too, in its words.
pub async fn retry_preview(
    state: &Runs,
    run_id: String,
    node_id: String,
    iter: Option<i64>,
) -> Response {
    let events = match load_events(state, &run_id).await {
        Ok(e) => e,
        Err(e) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}")).into_response();
        }
    };
    let run_state = match projection::project(&events) {
        Some(s) => s,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "run not found" })),
            )
                .into_response();
        }
    };
    if let Some(refusal) = unknown_node(state, &run_state, &node_id) {
        return refusal;
    }

    // The Relaunch of a node whose Runner was lost is its recover: it
    // invalidates nothing (CORE-528).
    if crate::application::commands::retry_is_recover(state, &events, &run_state, &node_id, iter) {
        return (
            StatusCode::OK,
            Json(serde_json::json!({
                "downstream": [],
                "affected_count": 0,
                "with_artifacts": [],
                "sessions_ended": [],
            })),
        )
            .into_response();
    }

    let repo_root = effective_repo_root(state, &run_state);
    let pipeline_path = {
        let run_scoped =
            run_scoped_pipeline_path(&crate::application::paths::run_dir(state, &run_state));
        if run_scoped.exists() {
            run_scoped
        } else {
            resolve_pipeline_path(&repo_root, &run_state.pipeline_name)
        }
    };
    let Ok(yaml) = std::fs::read_to_string(&pipeline_path) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "cannot read pipeline" })),
        )
            .into_response();
    };
    let Ok(parse_result) = pipeline::parse_pipeline(&yaml) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "cannot parse pipeline" })),
        )
            .into_response();
    };
    let pipeline_def = parse_result.pipeline;

    let target = match RetryTarget::resolve(&pipeline_def, &run_state, &node_id, iter) {
        Ok(target) => target,
        Err(message) => {
            return crate::adapters::http::verdicts::retry_response(
                &RetryVerdict::rejected_untouched(message),
            );
        }
    };

    let worktree_dir = crate::application::paths::run_worktree(state, &run_state);
    let artifacts_dir = worktree_dir.join(".pdo").join("artifacts");

    // The members of a bounded loop the Retry moves to its next lap
    // (`loop_relap`) are reset too, so they stay listed; their files are kept,
    // only their next laps write new ones.
    let RetryReset {
        downstream,
        lap,
        sessions,
        ..
    } = RetryReset::of(&pipeline_def, &run_state, &events, &node_id, target.lap);

    // A member some laps of which are reset loses what it wrote there: its other
    // laps are kept.
    let scope = |id: &str| lap.as_ref().and_then(|l: &LapReset| l.scope_of(id));
    let with_artifacts: Vec<&String> = downstream
        .iter()
        .filter(|id| !reset_paths(&artifacts_dir, id, scope(id)).is_empty())
        .collect();

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "downstream": downstream,
            "affected_count": with_artifacts.len(),
            "with_artifacts": with_artifacts,
            "sessions_ended": sessions,
        })),
    )
        .into_response()
}
