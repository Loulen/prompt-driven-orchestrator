//! The État de fusion of a Run wherever its files are: a Run sans dépôt, a
//! Run under the Racine des Runs, a Run on a provided Runner. Against the real
//! daemon, with the test extension.
//!
//! - A Run sans dépôt has no git: « no deliverable », live and archived,
//!   never an error nor « unreadable ».
//! - Under the Racine des Runs, a secondary's snapshot is read in the run dir
//!   the Run froze, live, and its head is kept at the archive before the
//!   teardown removes it.
//! - On a provided Runner, the Run's branch is read in the daemon's
//!   repository, where its mirror follows the pushed branch, even with a
//!   Racine des Runs set; its archive keeps that head.

use std::time::Duration;

use serde_json::{json, Value};

use crate::common::flow::{git, git_init, post_json, wait_node_status, wait_run_status};
use crate::common::TestDaemon;
use crate::extension_merge_state::{archive, branch, daemon, git_at, launch, merge};
use crate::provided_runner::{create_run, fixture, script, wait_for};

async fn set_runs_root(daemon: &TestDaemon, root: &std::path::Path) {
    let resp = reqwest::Client::new()
        .put(format!("{}/settings", daemon.url()))
        .json(&json!({ "runs_root": root.to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "{}", resp.text().await.unwrap());
}

/// The `heads` the Run's `run_archived` kept.
async fn archived_heads(daemon: &TestDaemon, run_id: &str) -> Value {
    let events = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    let events = events
        .as_array()
        .cloned()
        .or_else(|| events["events"].as_array().cloned())
        .unwrap_or_default();
    events
        .iter()
        .rev()
        .find(|e| e["kind"] == "run_archived")
        .map(|e| e["payload"]["heads"].clone())
        .unwrap_or(Value::Null)
}

#[tokio::test]
async fn a_run_without_repository_has_no_deliverable_live_and_archived() {
    let daemon = daemon().await;
    let (status, project) = post_json(
        &daemon,
        "/projects",
        json!({ "name": "Veille", "members": [daemon.target_repo()] }),
    )
    .await;
    assert_eq!(status, 201, "{project}");
    let (status, created) = post_json(
        &daemon,
        "/runs",
        json!({
            "pipeline": "solo",
            "input": "go",
            "no_repo": true,
            "project_id": project["id"],
        }),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    let run_id = created["run_id"].as_str().unwrap().to_string();
    wait_node_status(&daemon, &run_id, "worker", "running").await;

    let read = merge(&daemon, &run_id).await;
    assert_eq!(read["status"], "no_deliverable", "live: {read}");
    assert_eq!(read["repos"], json!([]), "{read}");

    archive(&daemon, &run_id).await;
    let read = merge(&daemon, &run_id).await;
    assert_eq!(read["status"], "no_deliverable", "archived: {read}");
    assert_eq!(read["archived"], true, "{read}");
}

#[tokio::test]
async fn under_the_runs_root_a_secondary_is_read_in_the_frozen_run_dir_and_kept_at_the_archive() {
    let daemon = daemon().await;
    let root = tempfile::tempdir().unwrap();
    set_runs_root(&daemon, root.path()).await;
    let lib_dir = tempfile::tempdir().unwrap();
    let lib = lib_dir.path().join("lib");
    git_init(&lib).unwrap();
    let lib_path = lib.to_string_lossy().to_string();
    let run_id = launch(
        &daemon,
        json!({
            "target_repos": [
                { "repo": daemon.target_repo(), "base_branch": "main" },
                { "repo": lib_path, "base_branch": "main" },
            ],
        }),
    )
    .await;
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    let alias = run["target_repos"][0]["alias"]
        .as_str()
        .unwrap()
        .to_string();
    let repo_name = daemon.repo_root().file_name().unwrap().to_owned();
    let run_dir = root.path().join(repo_name).join(&run_id);
    let snapshot = run_dir.join("repos").join(&alias);
    assert!(snapshot.is_dir(), "the snapshot under the Racine des Runs");
    std::fs::write(snapshot.join("sdk.txt"), "sdk\n").unwrap();
    git(&snapshot, &["add", "sdk.txt"]);
    git(&snapshot, &["commit", "-q", "-m", "sdk"]);
    let lib_head = git(&snapshot, &["rev-parse", "HEAD"]);
    // The agent writes its output where it works: under the root.
    let out = run_dir.join("worktree/.pdo/artifacts/worker/iter-1/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("output.md"), "artifact\n").unwrap();
    let (status, body) = post_json(
        &daemon,
        &format!("/runs/{run_id}/nodes/worker/done"),
        json!({ "iter": 1 }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    wait_run_status(&daemon, &run_id, "completed").await;

    let read = merge(&daemon, &run_id).await;
    let repos = read["repos"].as_array().unwrap();
    let secondary = repos.iter().find(|r| r["repo"] == lib_path.as_str());
    assert_eq!(
        secondary.map(|r| r["status"].clone()),
        Some(json!("not_merged")),
        "its snapshot read in the frozen run dir: {read}"
    );

    archive(&daemon, &run_id).await;
    assert!(!snapshot.exists(), "the teardown removed the snapshot");
    assert_eq!(
        archived_heads(&daemon, &run_id).await[&lib_path],
        json!(lib_head),
        "read before the teardown"
    );
    git_at(
        &lib,
        "2026-12-01T10:00:00Z",
        &["merge", "-q", "--no-ff", "-m", "sdk", &lib_head],
    );
    let read = merge(&daemon, &run_id).await;
    let secondary = &read["repos"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["repo"] == lib_path.as_str())
        .cloned()
        .unwrap();
    assert_eq!(secondary["status"], "merged", "{read}");
}

#[tokio::test]
async fn on_a_provided_runner_the_branch_is_read_in_the_daemons_repository_and_kept_at_the_archive()
{
    let f = fixture([script("a"), script("b")], |_| {}).await;
    let root = tempfile::tempdir().unwrap();
    set_runs_root(&f.daemon, root.path()).await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to complete",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert!(run["runner"].is_string(), "on the provided Runner: {run:#}");

    let repo = f.daemon.repo_root().to_path_buf();
    let read = merge(&f.daemon, &run_id).await;
    assert_eq!(read["status"], "not_merged", "{read}");
    let head = git(&repo, &["rev-parse", &branch(&run_id)]);

    archive(&f.daemon, &run_id).await;
    assert_eq!(
        archived_heads(&f.daemon, &run_id).await[f.daemon.target_repo()],
        json!(head),
        "the head the mirror followed, read before the Runner forgot the Run"
    );
    git_at(
        &repo,
        "2026-12-01T11:00:00Z",
        &["merge", "-q", "--squash", &head],
    );
    git_at(
        &repo,
        "2026-12-01T11:00:00Z",
        &["commit", "-q", "-m", "squash"],
    );
    // Its source is the remote branch it was cut from (`origin/main`).
    git(&repo, &["push", "-q", "origin", "main"]);
    let read = merge(&f.daemon, &run_id).await;
    assert_eq!(
        (&read["status"], &read["archived"]),
        (&json!("merged"), &json!(true)),
        "{read}"
    );
}
