//! `recover_node` on an ended Run: a refused recovery leaves it ended, its log
//! untouched; an admitted one writes the re-open, its audit, then the start.

use std::sync::Arc;

use axum::http::StatusCode;
use pdo_workspace::adapters::git::worktrees::worktree_dir_for_run;
use pretty_assertions::assert_eq;
use serde_json::{json, Value};

use crate::harness::event_log::{project, Event, EventKind, RunStatus};
use crate::harness::*;
use crate::helpers::*;

const RUN: &str = "ended";
const RECOVER: &str = r#"{"kind":"recover_node","node_id":"worker","iter":1}"#;

/// A session whose harness resumes, and whose conversation PDO cannot read:
/// recovering its node re-attaches it.
fn resumable() -> Value {
    json!({ "node_type": "agent", "harness": "opencode" })
}

/// The conversation of a session that never wrote one: recovering its node
/// restarts it.
fn never_written() -> Value {
    json!({
        "node_type": "agent",
        "harness": "claude",
        "session_id": "9d3c3a61-0000-4000-8000-000000000002",
    })
}

/// A halted Run whose `worker` was interrupted, started with `payload`.
async fn ended(root: &std::path::Path, payload: Value) -> Arc<TestState> {
    write_test_pipeline(root, "p");
    let state = test_state_with_dir(root).await;
    let started = json!({
        "pipeline_name": "p",
        "node_defs": [{
            "id": "worker", "node_type": payload["node_type"], "isolated_worktree": false,
            "inputs": [], "outputs": [],
        }],
        "edges": [],
    });
    let started = seed_event(RUN, EventKind::RunStarted, None, None, Some(started));
    append_event(&state, &started).await.unwrap();
    for (kind, payload) in [
        (EventKind::NodeStarted, Some(payload)),
        (EventKind::NodeInterrupted, None),
    ] {
        let event = seed_event(RUN, kind, Some("worker"), Some(1), payload);
        append_event(&state, &event).await.unwrap();
    }
    seed_run_terminal(&state, RUN, EventKind::RunHalted).await;
    state
}

fn working_dir(root: &std::path::Path) {
    std::fs::create_dir_all(worktree_dir_for_run(root, RUN)).unwrap();
}

/// What a recovery wrote after `before` events: each command, and the starts.
fn written(events: &[Event], before: usize) -> Vec<String> {
    events[before..]
        .iter()
        .map(|e| match e.kind {
            EventKind::CommandIssued => e.payload.as_ref().unwrap()["command"]
                .as_str()
                .unwrap()
                .to_string(),
            ref kind => format!("{kind:?}"),
        })
        .collect()
}

/// The recovery of `worker` answers `status` and `error`, and changes nothing.
async fn refused(state: &Arc<TestState>, status: StatusCode, error: &str) {
    let before = load_events(&state.db, RUN).await.unwrap().len();
    let (got, _, body) = command_triplet(state, RUN, RECOVER).await;
    assert_eq!(got, status, "{body}");
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["error"], error, "{body}");
    let events = load_events(&state.db, RUN).await.unwrap();
    assert_eq!(written(&events, before), Vec::<String>::new(), "{error}");
    assert_eq!(project(&events).unwrap().status, RunStatus::Halted);
}

#[tokio::test]
async fn a_script_node_is_not_recovered_and_its_run_stays_ended() {
    let tmp = tempfile::tempdir().unwrap();
    working_dir(tmp.path());
    let state = ended(tmp.path(), json!({ "node_type": "script" })).await;
    refused(&state, StatusCode::CONFLICT, "script_not_resumable").await;
}

#[tokio::test]
async fn a_node_whose_working_directory_is_gone_leaves_its_run_ended() {
    let tmp = tempfile::tempdir().unwrap();
    let state = ended(tmp.path(), resumable()).await;
    refused(&state, StatusCode::CONFLICT, "worktree_missing").await;
}

/// Nothing queues a re-attach: at the cap it is refused, never a `2xx`.
#[tokio::test]
async fn at_the_session_cap_a_re_attach_is_refused_and_its_run_stays_ended() {
    let tmp = tempfile::tempdir().unwrap();
    working_dir(tmp.path());
    let state = ended(tmp.path(), resumable()).await;
    saturate_session_cap(&state).await;
    refused(&state, StatusCode::CONFLICT, "session_cap_reached").await;
}

/// The fallback of a recovery is a restart: refused, it leaves no audit either.
#[tokio::test]
async fn a_fallback_restart_refused_leaves_its_run_ended() {
    let tmp = tempfile::tempdir().unwrap();
    let state = ended(tmp.path(), never_written()).await;
    std::fs::remove_file(tmp.path().join(".pdo/pipelines/p.yaml")).unwrap();
    refused(
        &state,
        StatusCode::INTERNAL_SERVER_ERROR,
        "cannot read pipeline",
    )
    .await;
}

#[tokio::test]
async fn an_admitted_recovery_reopens_the_run_then_says_so_then_starts() {
    for (payload, mechanism, expected) in [
        (
            resumable(),
            "reattach",
            vec!["reopen_run", "recover_node", "NodeStarted"],
        ),
        (
            never_written(),
            "restart_with_artifacts",
            vec!["reopen_run", "recover_node", "restart_node", "NodeStarted"],
        ),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        working_dir(tmp.path());
        let state = ended(tmp.path(), payload).await;
        let before = load_events(&state.db, RUN).await.unwrap().len();
        let (status, _, body) = command_triplet(&state, RUN, RECOVER).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["mechanism"], mechanism, "{body}");
        let events = load_events(&state.db, RUN).await.unwrap();
        assert_eq!(
            written(&events, before)[..expected.len()],
            expected,
            "{mechanism}"
        );
    }
}
