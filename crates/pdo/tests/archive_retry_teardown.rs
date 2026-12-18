//! The **Archivage incomplet** shown and retried (`retry_teardown`), against
//! the real daemon and a real repository.
//!
//! - A run folder the daemon may not remove leaves the Run archived with its
//!   cause (it names the folder that refused), what is left and its size;
//!   the archived list counts it. Once the cause is fixed, a Retry removes
//!   the folder and ends it.
//! - A Retry that meets the same cause says it again, with its new attempt.
//! - A Retry on a Run already torn down still says it ended.
//! - A Run not archived refuses a Retry.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::common::flow::post_json;
use crate::common::TestDaemon;
use crate::extension_merge_state::{daemon, finish, launch};

fn run_dir(daemon: &TestDaemon, run_id: &str) -> PathBuf {
    daemon.repo_root().join(".pdo/runs").join(run_id)
}

fn durable(run_id: &str) -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap())
        .join(".pdo/runs")
        .join(run_id)
}

/// A folder of the run dir holding a file, made read-only: the file in it
/// cannot be removed. Returns the folder, to give its rights back.
fn lock_a_folder(daemon: &TestDaemon, run_id: &str) -> PathBuf {
    let locked = run_dir(daemon, run_id).join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(locked.join("stuck.bin"), vec![0u8; 4096]).unwrap();
    set_mode(&locked, 0o555);
    locked
}

fn set_mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

async fn command(daemon: &TestDaemon, run_id: &str, kind: &str) -> (u16, Value) {
    post_json(
        daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": kind }),
    )
    .await
}

/// The archived Runs' count of Archivages incomplets, and their rows.
async fn archived_list(daemon: &TestDaemon) -> (String, Vec<Value>) {
    let resp = reqwest::get(format!("{}/runs?archived=only", daemon.url()))
        .await
        .unwrap();
    let count = resp
        .headers()
        .get("x-archive-incomplete-count")
        .map(|v| v.to_str().unwrap().to_string())
        .unwrap_or_default();
    let rows = resp.json::<Vec<Value>>().await.unwrap();
    (count, rows)
}

async fn incomplete_events(daemon: &TestDaemon, run_id: &str) -> usize {
    let events = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    events
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "run_archive_incomplete")
        .count()
}

#[tokio::test]
async fn an_unremovable_run_folder_is_an_incomplete_archive_a_retry_ends() {
    let daemon = daemon().await;
    let run_id = launch(&daemon, json!({})).await;
    finish(&daemon, &run_id).await;
    let locked = lock_a_folder(&daemon, &run_id);

    let (code, body) = command(&daemon, &run_id, "cleanup_run").await;
    assert_eq!(code, 200, "{body}");
    daemon.teardowns_settled().await;

    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "archived");
    let incomplete = &run["archive_incomplete"];
    let cause = incomplete["cause"].as_str().unwrap();
    assert!(cause.contains("Removing the run folder"), "{cause}");
    assert!(cause.contains("ermission denied"), "{cause}");
    // The cause names the folder to fix, not only the run folder.
    assert!(
        cause.ends_with(&format!(" on {}", locked.display())),
        "{cause}"
    );
    let dir = run_dir(&daemon, &run_id).to_string_lossy().into_owned();
    assert_eq!(incomplete["left_on_disk"][0], dir.as_str());
    assert!(
        incomplete["bytes_left"].as_u64().unwrap() >= 4096,
        "{incomplete}"
    );
    let (count, rows) = archived_list(&daemon).await;
    assert_eq!(count, "1");
    let row = rows
        .iter()
        .find(|r| r["run_id"] == run_id.as_str())
        .unwrap();
    assert_eq!(row["archive_incomplete"]["cause"], cause);

    set_mode(&locked, 0o755);
    let (code, body) = command(&daemon, &run_id, "retry_teardown").await;
    assert_eq!(code, 202, "{body}");
    assert_eq!(body["status"], "queued");
    daemon.teardowns_settled().await;

    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert!(run.get("archive_incomplete").is_none(), "{run:#}");
    assert!(!run_dir(&daemon, &run_id).exists());
    let (count, rows) = archived_list(&daemon).await;
    assert_eq!(count, "0");
    let row = rows
        .iter()
        .find(|r| r["run_id"] == run_id.as_str())
        .unwrap();
    assert!(row.get("archive_incomplete").is_none(), "{row:#}");
    let _ = std::fs::remove_dir_all(durable(&run_id));
}

#[tokio::test]
async fn a_retry_that_meets_the_same_cause_says_it_again() {
    let daemon = daemon().await;
    let run_id = launch(&daemon, json!({})).await;
    finish(&daemon, &run_id).await;
    let locked = lock_a_folder(&daemon, &run_id);
    let (code, body) = command(&daemon, &run_id, "cleanup_run").await;
    assert_eq!(code, 200, "{body}");
    daemon.teardowns_settled().await;
    let first = daemon.get_json(&format!("/runs/{run_id}")).await["archive_incomplete"].clone();
    assert!(first.is_object());

    // A boot's resume says nothing new; a person's Retry says it again.
    daemon.resume_teardowns_tick().await;
    daemon.teardowns_settled().await;
    assert_eq!(incomplete_events(&daemon, &run_id).await, 1);
    let (code, _) = command(&daemon, &run_id, "retry_teardown").await;
    assert_eq!(code, 202);
    daemon.teardowns_settled().await;
    assert_eq!(incomplete_events(&daemon, &run_id).await, 2);
    let again = daemon.get_json(&format!("/runs/{run_id}")).await["archive_incomplete"].clone();
    assert_eq!(again["cause"], first["cause"]);

    set_mode(&locked, 0o755);
    let _ = std::fs::remove_dir_all(run_dir(&daemon, &run_id));
    let _ = std::fs::remove_dir_all(durable(&run_id));
}

#[tokio::test]
async fn a_retry_on_a_run_already_torn_down_still_says_it_ended() {
    let daemon = daemon().await;
    let run_id = launch(&daemon, json!({})).await;
    finish(&daemon, &run_id).await;
    let (code, body) = command(&daemon, &run_id, "cleanup_run").await;
    assert_eq!(code, 200, "{body}");
    daemon.teardowns_settled().await;
    assert!(!run_dir(&daemon, &run_id).exists());

    // A row still drawn incomplete: its Retry is answered, never left pending.
    let (code, _) = command(&daemon, &run_id, "retry_teardown").await;
    assert_eq!(code, 202);
    daemon.teardowns_settled().await;
    let events = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    assert!(events
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["kind"] == "run_teardown_done"));
    let _ = std::fs::remove_dir_all(durable(&run_id));
}

#[tokio::test]
async fn a_run_not_archived_refuses_a_retry_of_its_teardown() {
    let daemon = daemon().await;
    let run_id = launch(&daemon, json!({})).await;
    finish(&daemon, &run_id).await;

    let (code, body) = command(&daemon, &run_id, "retry_teardown").await;
    assert_eq!(code, 409, "{body}");
    assert!(
        body["error"].as_str().unwrap().contains("not archived"),
        "{body}"
    );
}
