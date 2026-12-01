//! The Purge des caches over a real repository (ADR draft « le runtime purge
//! les caches de build d'un Run terminé »): at the terminal transition, and on
//! demand through `purge_caches`. Only directories carrying a valid
//! `CACHEDIR.TAG` go; the worktree, its files and the Run's branch stay.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use pretty_assertions::assert_eq;
use tower::ServiceExt;

use super::support::*;
use crate::harness::{append_event, build_router, event_log, TestState};
use crate::helpers::*;
use pdo_workspace::adapters::git::worktrees::create_worktree;

const TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# cargo\n";

/// A tagged build directory holding a 1 MiB file.
fn tagged(dir: &Path) {
    std::fs::create_dir_all(dir.join("debug")).unwrap();
    std::fs::write(dir.join("CACHEDIR.TAG"), TAG).unwrap();
    std::fs::write(dir.join("debug/big"), vec![0u8; 1 << 20]).unwrap();
}

/// A directory whose `CACHEDIR.TAG` lacks the signature: not a cache.
fn fake_tagged(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("CACHEDIR.TAG"), "Signature: none\n").unwrap();
    std::fs::write(dir.join("keep.txt"), "keep\n").unwrap();
}

/// A running Run over `repo` with its worktree on the branch `pdo/run-<id>`.
async fn running_run(state: &Arc<TestState>, repo: &Path, run_id: &str) -> std::path::PathBuf {
    seed_run_with_run_events(state, run_id, "build", &[]).await;
    let wt = repo.join(".pdo/runs").join(run_id).join("worktree");
    create_worktree(repo, &wt, &format!("pdo/run-{run_id}"), "HEAD").unwrap();
    wt
}

async fn run_event(state: &Arc<TestState>, run_id: &str, kind: event_log::EventKind) {
    let event = event_log::Event {
        id: None,
        run_id: run_id.into(),
        ts: pdo_kernel::clock::now_iso(),
        kind,
        node_id: None,
        iter: None,
        payload: None,
    };
    append_event(state, &event).await.unwrap();
}

async fn eventually_gone(path: &Path) {
    for _ in 0..500 {
        if !path.exists() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{} was never purged", path.display());
}

async fn purge_command(state: &Arc<TestState>, run_id: &str) -> (StatusCode, serde_json::Value) {
    let resp = build_router(state.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/runs/{run_id}/commands"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"kind": "purge_caches"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn a_terminal_run_loses_its_tagged_directories_and_keeps_the_rest() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    init_test_repo(repo);
    let state = test_state_with_dir(repo).await;
    let run_id = "purge-terminal";
    let wt = running_run(&state, repo, run_id).await;
    let run_dir = repo.join(".pdo/runs").join(run_id);
    let sub = run_dir.join("nodes/impl/iter-1");
    create_worktree(repo, &sub, &format!("pdo/sub-{run_id}-impl-1"), "HEAD").unwrap();
    let secondary = run_dir.join("repos/web");
    tagged(&wt.join("target"));
    tagged(&sub.join("target"));
    tagged(&secondary.join("target"));
    fake_tagged(&wt.join("not-a-cache"));

    run_event(&state, run_id, event_log::EventKind::RunCompleted).await;

    eventually_gone(&wt.join("target")).await;
    eventually_gone(&sub.join("target")).await;
    eventually_gone(&secondary.join("target")).await;
    assert!(
        wt.join("not-a-cache/keep.txt").exists(),
        "a fake tag purges nothing"
    );
    assert!(wt.join("README.md").exists(), "the worktree stays");
    assert!(sub.join("README.md").exists(), "the sub-worktree stays");
    run_git(
        repo,
        &["rev-parse", "--verify", &format!("pdo/run-{run_id}")],
    );
}

#[tokio::test]
async fn purge_caches_is_refused_while_running_and_purges_a_run_awaiting_its_user() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    init_test_repo(repo);
    let state = test_state_with_dir(repo).await;
    let run_id = "purge-awaiting";
    let wt = running_run(&state, repo, run_id).await;
    tagged(&wt.join("target"));

    let (status, body) = purge_command(&state, run_id).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(wt.join("target/debug/big").exists(), "nothing is purged");

    run_event(&state, run_id, event_log::EventKind::RunInterrupted).await;
    let (status, body) = purge_command(&state, run_id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body["bytes_freed"].as_u64().unwrap() >= 1 << 20,
        "the big file is counted: {body}"
    );
    assert_eq!(
        body["purged"],
        serde_json::json!([wt.join("target").to_string_lossy()])
    );
    assert!(!wt.join("target").exists());
    assert!(wt.join("README.md").exists());
    let (_, run) = reload_run_state(&state, run_id).await.unwrap();
    assert_eq!(
        run.status,
        event_log::RunStatus::AwaitingUser,
        "the Run still waits"
    );
}
