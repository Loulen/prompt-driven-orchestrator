//! What the archive of ONE Run does before it answers: its sessions stopped,
//! its page mounts released, the heads it has in each repository read,
//! `RunArchived` appended. Its teardown follows in the background
//! ([`super::queue`]).

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use tracing::{error, info};

use crate::application::events::append_event;
use crate::application::paths::{effective_repo_root, run_dir};
use crate::domain::event::{Event, EventKind};
use crate::domain::merge_state::ARCHIVED_HEADS;
use crate::domain::run_refs::tip_branch;
use crate::domain::state::RunState;
use crate::Runs;
use pdo_workspace::domain::worktree_layout::secondary_snapshot_in;

/// Stop every session of `run_state` and mark it `Archived`. No cascade and
/// no status precondition here: the caller ([`super::cleanup_run_with`]) has
/// already decided this Run must go.
pub async fn stop_and_archive(state: &Runs, run_state: &RunState) -> Result<(), Box<Response>> {
    let run_id = run_state.run_id.as_str();
    let runner = state.runner();
    for node in run_state.nodes.values() {
        // The items of a collection hold a session each.
        let mut laps: Vec<i64> = node.laps_at_work().iter().map(|lap| lap.iter).collect();
        if !laps.contains(&node.iter) {
            laps.push(node.iter);
        }
        for iter in laps {
            let session_name =
                pdo_session::domain::names::node_session_name(run_id, &node.node_id, iter);
            runner.kill_session(&session_name);
        }
    }
    runner.kill_session(&pdo_session::domain::names::manager_session_name(run_id));
    // Its Tentatives never come back: both ends of the link forget them.
    state.runner_link().forget_run(run_id);
    // An ad-hoc run shell stops before its worktree is torn down.
    runner.kill_session(&pdo_session::domain::names::shell_session_name(run_id));
    {
        // The page-mount lock is held for this Run's pages only, never across
        // a cascade nor a teardown.
        let _page_mount_guard = state.pages.hold().await;
        if let Err(error) = state.pages.release(run_id).await {
            error!("cleanup_run: failed to remove page mounts for run {run_id}: {error}");
            return Err(Box::new(
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": "page mount cleanup failed" })),
                )
                    .into_response(),
            ));
        }
    }

    // The heads the Run has in each repository, read BEFORE its teardown
    // removes its workspace (a provided Runner forgets the Run), its branch
    // and its snapshots: `RunArchived` keeps them, so its État de fusion
    // stays readable once they are cleaned.
    let heads = if run_state.place.no_repo {
        serde_json::Map::new()
    } else {
        heads_before_teardown(
            runner,
            &effective_repo_root(state, run_state),
            &run_dir(state, run_state),
            run_state,
        )
    };
    append_archived(state, run_id, heads).await
}

/// Append the Run's `RunArchived`, with the `heads` it had in each
/// repository (none: no payload).
async fn append_archived(
    state: &Runs,
    run_id: &str,
    heads: serde_json::Map<String, serde_json::Value>,
) -> Result<(), Box<Response>> {
    let archived_event = Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: EventKind::RunArchived,
        node_id: None,
        iter: None,
        payload: (!heads.is_empty()).then(|| {
            serde_json::Value::Object(serde_json::Map::from_iter([(
                ARCHIVED_HEADS.to_string(),
                serde_json::Value::Object(heads),
            )]))
        }),
    };
    if let Err(e) = append_event(state, &archived_event).await {
        error!("failed to append run_archived: {e}");
        return Err(Box::new(
            (StatusCode::INTERNAL_SERVER_ERROR, "event log error").into_response(),
        ));
    }
    info!("Run {run_id} archived, its teardown queued");
    Ok(())
}

/// The head of `run_state` in its primary repository (its branch) and in each
/// writable secondary (its snapshot in `run_dir`, the frozen one, wherever the
/// Racine des Runs put it), by repository, those that resolve.
pub(crate) fn heads_before_teardown(
    git: &dyn pdo_runner::application::Runner,
    repo_root: &std::path::Path,
    run_dir: &std::path::Path,
    run_state: &RunState,
) -> serde_json::Map<String, serde_json::Value> {
    let run_id = run_state.run_id.as_str();
    let primary = git
        .rev_parse(repo_root, &format!("refs/heads/{}", tip_branch(run_id)))
        .map(|sha| (repo_root.to_string_lossy().into_owned(), sha));
    let secondaries = run_state
        .target_repos
        .iter()
        .filter(|pin| !pin.read_only)
        .filter_map(|pin| {
            let snapshot = secondary_snapshot_in(run_dir, &pin.alias);
            snapshot.is_dir().then_some(())?;
            Some((pin.repo.clone(), git.rev_parse(&snapshot, "HEAD")?))
        });
    primary
        .into_iter()
        .chain(secondaries)
        .map(|(repo, sha)| (repo, serde_json::Value::String(sha)))
        .collect()
}
