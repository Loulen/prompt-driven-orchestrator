//! The Travail retenu of an isolated node's sub-worktree still on disk: what
//! it merged back into the Run's branch is checked with that branch; its own
//! commits and its uncommitted files refuse the archive.

use std::path::Path;

use axum::http::StatusCode;
use pretty_assertions::assert_eq;

use super::support::*;
use crate::harness::{append_event, event_log, TestState};
use crate::helpers::*;
use pdo_workspace::adapters::git::worktrees::{
    self, create_sub_worktree, create_worktree, sub_worktree_branch, sub_worktree_path,
};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A completed Run whose isolated node merged `foo.rs` back into the Run's
/// branch, its sub-worktree left on disk; answers the sub-worktree.
async fn run_with_merged_sub_worktree(
    state: &std::sync::Arc<TestState>,
    repo: &Path,
    run_id: &str,
) -> std::path::PathBuf {
    seed_run_with_node(state, run_id, "impl-1", true).await;
    append_event(
        state,
        &event_log::Event {
            id: None,
            run_id: run_id.into(),
            ts: pdo_kernel::clock::now_iso(),
            kind: event_log::EventKind::RunCompleted,
            node_id: None,
            iter: None,
            payload: None,
        },
    )
    .await
    .unwrap();
    let wt_dir = repo.join(".pdo/runs").join(run_id).join("worktree");
    let run_branch = format!("pdo/run-{run_id}");
    create_worktree(repo, &wt_dir, &run_branch, "HEAD").unwrap();
    let sub_dir = sub_worktree_path(repo, run_id, "impl-1", 1);
    let sub_branch = sub_worktree_branch(run_id, "impl-1", 1);
    create_sub_worktree(repo, &sub_dir, &sub_branch, &run_branch).unwrap();
    std::fs::write(sub_dir.join("foo.rs"), "fn main() {}\n").unwrap();
    let merged = commit_and_merge_sub_worktree(&sub_dir, &wt_dir, &sub_branch, "impl-1", 1);
    assert!(matches!(merged.unwrap(), worktrees::MergeResult::Success));
    sub_dir
}

#[tokio::test]
async fn a_sub_worktree_merged_back_is_checked_with_the_runs_branch() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    init_test_repo(repo);
    let state = test_state_with_dir(repo).await;
    let run_id = "retained-sub";
    let sub_dir = run_with_merged_sub_worktree(&state, repo, run_id).await;
    // Another branch holds the Run's branch: retained, its node's work too.
    git(repo, &["branch", "keep", &format!("pdo/run-{run_id}")]);

    assert_eq!(post_cleanup_run(&state, run_id).await, StatusCode::OK);
    assert!(!sub_dir.exists(), "archived: the sub-worktree went");
}

#[tokio::test]
async fn a_sub_worktree_commit_or_file_of_its_own_refuses_the_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    init_test_repo(repo);
    let state = test_state_with_dir(repo).await;
    let run_id = "pending-sub";
    let sub_dir = run_with_merged_sub_worktree(&state, repo, run_id).await;
    git(repo, &["branch", "keep", &format!("pdo/run-{run_id}")]);
    std::fs::write(sub_dir.join("late.rs"), "late\n").unwrap();
    git(&sub_dir, &["add", "late.rs"]);
    git(&sub_dir, &["commit", "-q", "-m", "late work"]);
    let late = git(&sub_dir, &["rev-parse", "HEAD"]);
    std::fs::write(sub_dir.join("left.txt"), "left\n").unwrap();

    let resp = cleanup_run(&state, run_id).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let repo_loss = &body["runs"][0]["repos"][0];
    assert_eq!(repo_loss["reason"], "not_integrated", "{body}");
    assert_eq!(
        repo_loss["commits"],
        serde_json::json!([{ "sha": late, "subject": "late work" }])
    );
    assert_eq!(
        repo_loss["files"],
        serde_json::json!(["nodes/impl-1/iter-1/left.txt"])
    );
    assert!(sub_dir.exists(), "nothing touched");
}
