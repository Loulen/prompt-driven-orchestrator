//! The *Purge des caches* of a Run (ADR draft « le runtime purge les caches de
//! build d'un Run terminé »): at its terminal transition, by the runtime itself
//! ([`purge_on_terminal`]), or on demand through the `purge_caches` command
//! ([`purge_caches`]). Either way the Runner ([`crate::application::ports::BuildCaches`])
//! removes the *Caches de build* under the Run's directory; branch, worktree,
//! outputs and transcripts stay.

use std::path::PathBuf;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use tracing::{info, warn};

use crate::application::events::{load_projected, reload_run_state};
use crate::application::paths::effective_repo_root;
use crate::domain::build_cache::{purge_refusal, PurgeReport};
use crate::domain::state::RunState;
use crate::Runs;

/// The directory that holds a Run's worktree, sub-worktrees and secondary
/// snapshots: `<repo>/.pdo/runs/<run-id>`.
fn run_dir(state: &Runs, run_state: &RunState) -> PathBuf {
    effective_repo_root(state, run_state)
        .join(".pdo")
        .join("runs")
        .join(&run_state.run_id)
}

/// Say in the daemon's log what a purge freed, and where it failed.
/// `origin` names who asked (« terminal », « command »).
fn log_report(run_id: &str, origin: &str, report: &PurgeReport) {
    info!(
        "run {run_id}: build caches purged ({origin}): {} byte(s) freed in {} cache(s)",
        report.bytes_freed,
        report.purged.len()
    );
    for error in &report.errors {
        warn!("run {run_id}: build cache purge ({origin}) failed on {error}");
    }
}

/// The runtime's own purge, at a Run's terminal transition. Detached: the
/// transition waits only for the reload of the Run's state, never for the
/// walk, and never fails because of it; a failure only reaches the daemon's
/// log, with the Run.
pub async fn purge_on_terminal(state: &Runs, run_id: &str) {
    let Some((_, run_state)) = reload_run_state(state, run_id).await else {
        warn!("run {run_id}: build caches not purged, its state cannot be read");
        return;
    };
    let caches = state.build_caches.clone();
    let dir = run_dir(state, &run_state);
    let run_id = run_id.to_string();
    tokio::task::spawn_blocking(move || {
        log_report(&run_id, "terminal", &caches.purge(&dir));
    });
}

/// `POST /runs/{run_id}/commands {"kind":"purge_caches"}`: purge the caches of
/// a Run that is not running. `409` on a `running` or `archived` Run; else `200`
/// with the bytes freed, the caches purged and what could not be removed.
pub async fn purge_caches(state: &Runs, run_id: &str) -> Response {
    let (_, run_state) = match load_projected(state, run_id).await {
        Ok(t) => t,
        Err(resp) => return *resp,
    };
    if let Some(reason) = purge_refusal(&run_state.status) {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "error": reason })),
        )
            .into_response();
    }
    let caches = state.build_caches.clone();
    let dir = run_dir(state, &run_state);
    let report = match tokio::task::spawn_blocking(move || caches.purge(&dir)).await {
        Ok(report) => report,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("the purge did not finish: {e}") })),
            )
                .into_response()
        }
    };
    log_report(run_id, "command", &report);
    (StatusCode::OK, Json(report)).into_response()
}
