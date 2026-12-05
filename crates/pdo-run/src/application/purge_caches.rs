//! The *Purge des caches* of a Run (ADR-0112): at its terminal transition, by
//! the runtime itself ([`purge_on_terminal`]), or on demand through the
//! `purge_caches` command ([`purge_caches`]). Either way the embedded Runner
//! ([`crate::application::ports::BuildCaches`]) removes the *Caches de build*
//! under the Run's directory on the daemon's disk (a provided Runner's Run:
//! its mirror), and a Run on a provided Runner has its cloned workspace
//! purged there too, through the runner contract
//! ([`pdo_runner::application::RunnerRegistry::purge_caches`]); a purge that
//! Runner cannot do is recorded as not done. Branch, worktree, outputs and
//! transcripts stay.

use std::path::PathBuf;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use pdo_runner::application::{RunnerPurge, RunnerRegistry};
use serde::Serialize;
use tracing::{info, warn};

use crate::application::events::{load_projected, reload_run_state};
use crate::domain::build_cache::{purge_refusal, PurgeReport};
use crate::domain::state::RunState;
use crate::Runs;

/// The directory that holds a Run's worktree, sub-worktrees and secondary
/// snapshots: its run dir, wherever the Racine des Runs put it (CORE-383).
fn run_dir(state: &Runs, run_state: &RunState) -> PathBuf {
    crate::application::paths::run_dir(state, run_state)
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

/// Say in the daemon's log what the purge did on the Run's provided Runner,
/// or that it was not done and why.
fn log_runner(run_id: &str, origin: &str, purge: &RunnerPurge) {
    if purge.done {
        info!(
            "run {run_id}: build caches purged on Runner `{}` ({origin}): {} byte(s) freed in {} cache(s)",
            purge.runner,
            purge.report.bytes_freed,
            purge.report.purged.len()
        );
        for error in &purge.report.errors {
            warn!(
                "run {run_id}: build cache purge on Runner `{}` ({origin}) failed on {error}",
                purge.runner
            );
        }
    } else {
        warn!(
            "run {run_id}: build caches not purged on Runner `{}` ({origin}): {}",
            purge.runner,
            purge.reason.as_deref().unwrap_or("no reason given")
        );
    }
}

/// What a `purge_caches` answers: the purge of the daemon's disk (the
/// embedded Runner's, a provided Runner's mirror), and, for a Run on a
/// provided Runner, the purge there.
#[derive(Debug, Serialize)]
pub struct PurgeOutcome {
    #[serde(flatten)]
    pub local: PurgeReport,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runner: Option<RunnerPurge>,
}

/// Purge the Run's caches on the daemon's disk, then on its provided Runner
/// (if any). Blocking: the walk, and the Runner's answer over its link.
fn purge_everywhere(
    caches: &dyn crate::application::ports::BuildCaches,
    runners: &RunnerRegistry,
    run_id: &str,
    dir: &std::path::Path,
    origin: &str,
) -> PurgeOutcome {
    let local = caches.purge(dir);
    log_report(run_id, origin, &local);
    let runner = runners.purge_caches(run_id);
    if let Some(purge) = &runner {
        log_runner(run_id, origin, purge);
    }
    PurgeOutcome { local, runner }
}

/// The runtime's own purge, at a Run's terminal transition. Detached: the
/// transition waits only for the reload of the Run's state, never for the
/// walk nor for a provided Runner, and never fails because of them; a
/// failure only reaches the daemon's log, with the Run.
pub async fn purge_on_terminal(state: &Runs, run_id: &str) {
    let Some((_, run_state)) = reload_run_state(state, run_id).await else {
        warn!("run {run_id}: build caches not purged, its state cannot be read");
        return;
    };
    let caches = state.build_caches.clone();
    let runners = state.runners().clone();
    let dir = run_dir(state, &run_state);
    let run_id = run_id.to_string();
    tokio::task::spawn_blocking(move || {
        purge_everywhere(caches.as_ref(), &runners, &run_id, &dir, "terminal");
    });
}

/// `POST /runs/{run_id}/commands {"kind":"purge_caches"}`: purge the caches of
/// a Run that is not running. `409` on a `running` or `archived` Run; else `200`
/// with the bytes freed, the caches purged and what could not be removed on
/// the daemon's disk, and for a Run on a provided Runner, `runner`: the purge
/// there, or why it was not done ([`PurgeOutcome`]).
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
    let runners = state.runners().clone();
    let dir = run_dir(state, &run_state);
    let id = run_id.to_string();
    let outcome = tokio::task::spawn_blocking(move || {
        purge_everywhere(caches.as_ref(), &runners, &id, &dir, "command")
    })
    .await;
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("the purge did not finish: {e}") })),
            )
                .into_response()
        }
    };
    state.request_disk_measure();
    (StatusCode::OK, Json(outcome)).into_response()
}
