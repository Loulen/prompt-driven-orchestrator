//! The archive **answers before the teardown** (ADR draft « l'archivage répond
//! avant le démontage »), against the real daemon and a real repository.
//!
//! - A parent of 10 children answers `archived` with its children listed,
//!   every Run `archived` at once, while their teardowns, held by the test,
//!   have not started: their folders are still on the disk, their outputs and
//!   their pipeline read. Released, the teardowns copy then remove.
//! - A daemon stopped before a teardown resumes it at its next boot.
//! - A teardown that ends after an Archivage incomplet says it is done.
//! - A node live when its Run was archived is `interrupted` after a restart.

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::common::flow::{
    git, git_init, post_json, solo_pipeline_yaml, wait_node_status, wait_run_status, worktree,
    write_pipeline,
};
use crate::common::TestDaemon;
use crate::extension_merge_state::{daemon, finish, launch};

/// A completed child of `parent`, created from its worker's session.
async fn child_of(daemon: &TestDaemon, parent: &str) -> String {
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .header("X-PDO-Session-Run-Id", parent)
        .header("X-PDO-Session-Node-Id", "worker")
        .json(&json!({
            "pipeline": "solo",
            "input": "child",
            "target_repo": daemon.target_repo(),
            "source_branch": "main",
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);
    let child = resp.json::<Value>().await.unwrap()["run_id"]
        .as_str()
        .unwrap()
        .to_string();
    wait_node_status(daemon, &child, "worker", "running").await;
    finish(daemon, &child).await;
    child
}

fn run_dir(daemon: &TestDaemon, run_id: &str) -> PathBuf {
    daemon.repo_root().join(".pdo/runs").join(run_id)
}

fn durable(daemon: &TestDaemon, run_id: &str) -> PathBuf {
    daemon.durable_run_dir(run_id)
}

/// An output the Run's worker left, in its artifacts.
fn leave_output(daemon: &TestDaemon, run_id: &str) {
    let dir = worktree(daemon, run_id).join(".pdo/artifacts/note");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("output.md"), format!("kept of {run_id}\n")).unwrap();
}

async fn read_output(daemon: &TestDaemon, run_id: &str) -> (u16, String) {
    let resp = reqwest::get(format!(
        "{}/runs/{run_id}/artifact?path=note/output.md",
        daemon.url()
    ))
    .await
    .unwrap();
    (resp.status().as_u16(), resp.text().await.unwrap())
}

#[tokio::test]
async fn a_parent_of_ten_answers_archived_before_any_teardown_then_they_copy_and_remove() {
    let daemon = daemon().await;
    let parent = launch(&daemon, json!({})).await;
    let mut children = Vec::new();
    for _ in 0..10 {
        children.push(child_of(&daemon, &parent).await);
    }
    finish(&daemon, &parent).await;
    for child in &children {
        leave_output(&daemon, child);
    }

    daemon.arm_teardown_gate();
    let started = std::time::Instant::now();
    let (code, body) = post_json(
        &daemon,
        &format!("/runs/{parent}/commands"),
        json!({ "kind": "cleanup_run" }),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
    assert_eq!(body["status"], "archived");
    let mut listed: Vec<String> =
        serde_json::from_value(body["archived_children"].clone()).unwrap();
    listed.sort();
    let mut expected = children.clone();
    expected.sort();
    assert_eq!(listed, expected);

    // Every Run is archived from the answer on; no teardown has started.
    for run_id in children.iter().chain(std::iter::once(&parent)) {
        let run = daemon.get_json(&format!("/runs/{run_id}")).await;
        assert_eq!(run["status"], "archived", "{run_id}");
        assert!(run_dir(&daemon, run_id).is_dir(), "{run_id} left the disk");
    }
    // `pdo disk` lists an archived Run while its folders are there.
    daemon.measure_disk_tick().await;
    let health = daemon.get_json("/disk/health").await;
    let listed = health["runs"].as_array().unwrap();
    assert!(
        listed
            .iter()
            .any(|r| r["run_id"] == parent.as_str() && r["status"] == "archived"),
        "{health}"
    );
    // Meanwhile, an archived Run's outputs and its pipeline read.
    let child = &children[0];
    assert!(!durable(&daemon, child).join("artifacts").exists());
    let (status, text) = read_output(&daemon, child).await;
    assert_eq!(
        (status, text.as_str()),
        (200, format!("kept of {child}\n").as_str())
    );
    let pipeline = reqwest::get(format!("{}/runs/{child}/pipeline", daemon.url()))
        .await
        .unwrap();
    assert_eq!(pipeline.status(), 200);

    daemon.release_teardown_gate();
    daemon.teardowns_settled().await;
    daemon.measure_disk_tick().await;
    let health = daemon.get_json("/disk/health").await;
    assert!(
        !health["runs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["run_id"] == parent.as_str()),
        "{health}"
    );
    for run_id in children.iter().chain(std::iter::once(&parent)) {
        assert!(
            !run_dir(&daemon, run_id).exists(),
            "{run_id} stays on the disk"
        );
        let branches = git(
            daemon.repo_root(),
            &["branch", "--list", &format!("pdo/run-{run_id}")],
        );
        assert!(branches.trim().is_empty(), "{run_id}: {branches}");
    }
    // Copied before removed: the outputs read from the durable store.
    let (status, text) = read_output(&daemon, child).await;
    assert_eq!(
        (status, text.as_str()),
        (200, format!("kept of {child}\n").as_str())
    );
    assert!(durable(&daemon, child)
        .join("artifacts/note/output.md")
        .is_file());
    // A teardown that went well says nothing more.
    let kinds = event_kinds(&daemon, child).await;
    assert!(
        !kinds.iter().any(|k| k == "run_archive_incomplete"),
        "{kinds:?}"
    );
    assert!(!kinds.iter().any(|k| k == "run_teardown_done"), "{kinds:?}");
    for run_id in children.iter().chain(std::iter::once(&parent)) {
        let _ = std::fs::remove_dir_all(durable(&daemon, run_id));
    }
}

#[tokio::test]
async fn a_teardown_a_stopped_daemon_did_not_do_resumes_at_its_next_boot() {
    let root = tempfile::tempdir().unwrap();
    write_pipeline(root.path(), "solo", &solo_pipeline_yaml("solo", false)).unwrap();
    git_init(root.path()).unwrap();
    let repo = root.path().to_string_lossy().into_owned();
    let dir = |run_id: &str| root.path().join(".pdo/runs").join(run_id);

    let first = TestDaemon::spawn_at(root.path()).await.unwrap();
    let run_id = launch(&first, json!({ "target_repo": repo })).await;
    // Its repository is `root`, not the daemon's tempdir `finish` writes in.
    let out = dir(&run_id).join("worktree/.pdo/artifacts/worker/iter-1/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("output.md"), "artifact\n").unwrap();
    let (code, body) = post_json(
        &first,
        &format!("/runs/{run_id}/nodes/worker/done"),
        json!({ "iter": 1 }),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    wait_run_status(&first, &run_id, "completed").await;
    first.arm_teardown_gate();
    let (code, body) = post_json(
        &first,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "cleanup_run" }),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    assert!(dir(&run_id).is_dir());
    drop(first);

    let second = TestDaemon::spawn_at(root.path()).await.unwrap();
    // The boot queues it in the background: wait for it to be queued, then done.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while dir(&run_id).exists() && std::time::Instant::now() < deadline {
        second.teardowns_settled().await;
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(!dir(&run_id).exists(), "the teardown did not resume");
    assert!(git(
        root.path(),
        &["branch", "--list", &format!("pdo/run-{run_id}")]
    )
    .trim()
    .is_empty());
    wait_run_status(&second, &run_id, "archived").await;
    // Idempotent: a second pass over a Run torn down does nothing.
    second.resume_teardowns_tick().await;
    second.teardowns_settled().await;
    assert!(!dir(&run_id).exists());
    let _ = std::fs::remove_dir_all(durable(&second, &run_id));
}

/// The page of the Run must not show its node running for ever: it reads
/// `stopped` as soon as the Run is archived, and still after a restart.
#[tokio::test]
async fn a_run_archived_with_a_live_node_shows_it_stopped() {
    let root = tempfile::tempdir().unwrap();
    write_pipeline(root.path(), "solo", &solo_pipeline_yaml("solo", false)).unwrap();
    git_init(root.path()).unwrap();
    let repo = root.path().to_string_lossy().into_owned();

    let first = TestDaemon::spawn_at(root.path()).await.unwrap();
    let run_id = launch(&first, json!({ "target_repo": repo })).await;
    wait_node_status(&first, &run_id, "worker", "running").await;
    let (code, body) = post_json(
        &first,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "cleanup_run" }),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    let run = first.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["worker"]["status"], "stopped", "{run}");
    first.teardowns_settled().await;
    drop(first);

    let second = TestDaemon::spawn_at(root.path()).await.unwrap();
    wait_node_status(&second, &run_id, "worker", "stopped").await;
    wait_run_status(&second, &run_id, "archived").await;
    let _ = std::fs::remove_dir_all(durable(&second, &run_id));
}

async fn event_kinds(daemon: &TestDaemon, run_id: &str) -> Vec<String> {
    let events = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    events
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["kind"].as_str().map(String::from))
        .collect()
}

#[tokio::test]
async fn a_teardown_that_ends_after_an_incomplete_archive_says_it_is_done() {
    let daemon = daemon().await;
    let run_id = launch(&daemon, json!({})).await;
    finish(&daemon, &run_id).await;
    let mirror = run_dir(&daemon, &run_id).join("transcripts");
    std::fs::create_dir_all(mirror.join("-w")).unwrap();
    std::fs::write(mirror.join("-w/s.jsonl"), "{}\n").unwrap();
    // Where the copy goes, a file: it cannot land.
    std::fs::create_dir_all(durable(&daemon, &run_id)).unwrap();
    std::fs::write(durable(&daemon, &run_id).join("transcripts"), "in the way").unwrap();

    let (code, body) = post_json(
        &daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "cleanup_run" }),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    daemon.teardowns_settled().await;
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert!(run["archive_incomplete"].is_object(), "{run:#}");
    assert!(run_dir(&daemon, &run_id).is_dir());

    std::fs::remove_file(durable(&daemon, &run_id).join("transcripts")).unwrap();
    daemon.resume_teardowns_tick().await;
    daemon.teardowns_settled().await;
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert!(run.get("archive_incomplete").is_none(), "{run:#}");
    assert!(event_kinds(&daemon, &run_id)
        .await
        .contains(&"run_teardown_done".to_string()));
    assert!(!run_dir(&daemon, &run_id).exists());
    assert!(durable(&daemon, &run_id)
        .join("transcripts/-w/s.jsonl")
        .is_file());
    let _ = std::fs::remove_dir_all(durable(&daemon, &run_id));
}
