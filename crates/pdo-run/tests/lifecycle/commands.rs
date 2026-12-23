//! The commands of a Run (`POST /runs/{id}/commands`) on a real git repository and through their route.

use pretty_assertions::assert_eq;

use pdo_workspace::adapters::git::worktrees::{create_worktree, worktree_dir_for_run};

use axum::http::StatusCode;

use crate::harness::*;
use crate::helpers::*;

/// A command is posted as JSON and answered in JSON, refusals included. What each one does is told by
/// `tests/use_cases/commands.rs`.
#[tokio::test]
async fn a_command_is_posted_to_its_run() {
    let tmp = tempfile::tempdir().unwrap();
    let state = test_state_with_dir(tmp.path()).await;
    seed_completed_run(&state, "r1").await;
    for (run, command, status, answer) in [
        (
            "r1",
            r#"{"kind": "ghost"}"#,
            400,
            r#"{"error":"unknown command: ghost"}"#,
        ),
        (
            "never-started",
            r#"{"kind": "pause_run"}"#,
            404,
            r#"{"error":"run not found"}"#,
        ),
        (
            "r1",
            r#"{"kind": "rename_run", "name": "Fix the login"}"#,
            200,
            r#"{"ok":true}"#,
        ),
    ] {
        let (got, content_type, body) = command_triplet(&state, run, command).await;
        assert_eq!((got.as_u16(), body.as_str()), (status, answer), "{command}");
        assert_eq!(content_type, "application/json", "{command}");
    }
}

/// CORE-231: a non-isolated node's `NodeStarted` records where the Run's
/// worktree stood (`run_head_sha`): its delivery's `before`, so the commits
/// the node makes itself stay inside its Review pair.
#[tokio::test]
async fn a_non_isolated_spawn_records_the_run_worktree_head() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    write_test_pipeline(dir, "head-pipe");
    init_test_repo(dir);
    let state = test_state_with_dir(dir).await;
    let run_id = "head-run";
    seed_run_for_node_control(&state, run_id, "head-pipe").await;
    let wt_dir = worktree_dir_for_run(dir, run_id);
    create_worktree(dir, &wt_dir, &format!("pdo/run-{run_id}"), "HEAD").unwrap();
    let head = pdo_workspace::adapters::git::revisions::rev_parse(&wt_dir, "HEAD").unwrap();

    let (status, _, body) = command_triplet(
        &state,
        run_id,
        r#"{"kind":"restart_node","node_id":"worker","iter":1}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got {body}");

    let events = load_events(&state.db, run_id).await.unwrap();
    let started = events
        .iter()
        .rfind(|e| e.kind == event_log::EventKind::NodeStarted)
        .expect("the restart spawned");
    let payload = started.payload.as_ref().unwrap();
    assert_eq!(payload["run_head_sha"], head.as_str(), "{payload}");
    assert!(
        payload["base_sha"].is_null(),
        "no sub-worktree, no cut: {payload}"
    );
}

#[tokio::test]
async fn restart_node_on_an_isolated_node_reuses_its_sub_worktree() {
    // #489, the class that mattered. `write_test_pipeline`'s `worker` is
    // non-isolated, so the repo's only `restart_node` happy path was
    // STRUCTURALLY incapable of seeing this bug: a non-isolated node owns no
    // sub-worktree, and `git worktree add -b` was never replayed.
    //
    // Here the first restart CREATES the sub-worktree and the second one has
    // to REUSE it. Pre-#489 the second call answered `200 {"ok":true}` with
    // `git worktree add -b` having failed 255 and no second `node_started` in
    // the log — the whole issue, in two HTTP calls.
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    write_isolated_node_pipeline(dir, "restart-cm");
    init_test_repo(dir);
    let state = test_state_with_dir(dir).await;
    let run_id = "restart-cm-run";
    seed_run_for_node_control(&state, run_id, "restart-cm").await;

    // The Run's pipeline worktree has to exist: a sub-worktree is cut from
    // `pdo/run-<id>`.
    let wt_dir = worktree_dir_for_run(dir, run_id);
    create_worktree(dir, &wt_dir, &format!("pdo/run-{run_id}"), "HEAD").unwrap();

    let sub_wt_dir =
        pdo_workspace::adapters::git::worktrees::sub_worktree_path(dir, run_id, "worker", 1);
    let body = r#"{"kind":"restart_node","node_id":"worker","iter":1}"#;

    let (status, _, first) = command_triplet(&state, run_id, body).await;
    assert_eq!(status, StatusCode::OK, "first restart: {first}");
    let first: serde_json::Value = serde_json::from_str(&first).unwrap();
    assert_eq!(first["reused_sub_worktree"], false, "the first cut creates");
    assert!(
        first["base_sha"].as_str().is_some_and(|s| !s.is_empty()),
        "a fresh cut records its base (#503): {first}"
    );
    assert!(sub_wt_dir.exists());

    // Uncommitted work the agent left behind — untracked AND tracked-modified.
    std::fs::write(sub_wt_dir.join("scratch.txt"), "in flight\n").unwrap();
    std::fs::write(sub_wt_dir.join("README.md"), "# edited by the agent\n").unwrap();

    let (status, _, second) = command_triplet(&state, run_id, body).await;
    assert_eq!(status, StatusCode::OK, "second restart: {second}");
    let second: serde_json::Value = serde_json::from_str(&second).unwrap();
    assert_eq!(
        second["reused_sub_worktree"], true,
        "the second restart must reuse the sub-worktree in place: {second}"
    );
    // #503 / ADR-0036: the base is CARRIED OVER, never re-derived. A missing or
    // re-derived base would disable (or falsely arm) the adoption escape hatch
    // for every restarted node.
    assert_eq!(
        second["base_sha"], first["base_sha"],
        "a reuse cuts nothing, so it reports the ORIGINAL base: {second}"
    );

    // The work survived — this is the guarantee #489-B adds.
    assert_eq!(
        std::fs::read_to_string(sub_wt_dir.join("scratch.txt")).unwrap(),
        "in flight\n"
    );
    assert_eq!(
        std::fs::read_to_string(sub_wt_dir.join("README.md")).unwrap(),
        "# edited by the agent\n"
    );

    // Two real re-spawns, not one plus a lie.
    let events = load_events(&state.db, run_id).await.unwrap();
    assert_eq!(
        count_events(&events, event_log::EventKind::NodeStarted, "worker"),
        2,
        "both restarts must have spawned: {events:?}"
    );
}
