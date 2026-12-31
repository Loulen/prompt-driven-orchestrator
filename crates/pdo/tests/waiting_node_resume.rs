//! CORE-685: a node that waits for a session slot in a Run paused or cancelled
//! starts on Resume or Reopen, once a slot has freed meanwhile.
//!
//! The sweep that wakes the waiting nodes passes over a stopped Run, and has no
//! timer: only the command that brings the Run back can ask for the slot again.
//! Real daemon, real `script` nodes, as in `waiting_loop_lap.rs`.

use crate::common::flow::{create_run, post_json, wait_node_status, wait_run_status};
use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::waiting_loop_lap::{
    events, open, position, script, seed, set_session_cap, wait_run_ended, write_pipeline, PLAIN,
};

/// One node that ends by itself as soon as it starts.
const SOLO_YAML: &str = r#"name: solo
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: work, name: work, type: script, outputs: [{ name: note }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: work, port: task }
  - source: { node: work, port: note }
    target: { node: end, port: result }
"#;

async fn spawn_daemon() -> (TestDaemon, tempfile::TempDir) {
    ensure_pdo_on_path();
    let gates = tempfile::tempdir().unwrap();
    let gates_path = gates.path().to_path_buf();
    let daemon = TestDaemon::spawn(move |repo| {
        write_pipeline(
            repo,
            "solo",
            SOLO_YAML,
            &[("work", script("", "note", PLAIN))],
        );
        seed(repo, &gates_path)
    })
    .await
    .unwrap();
    (daemon, gates)
}

/// Send the command `kind`, which must be accepted.
async fn command(daemon: &TestDaemon, run_id: &str, kind: &str) -> serde_json::Value {
    let (status, body) = post_json(
        daemon,
        &format!("/runs/{run_id}/commands"),
        serde_json::json!({ "kind": kind }),
    )
    .await;
    assert_eq!(status, 200, "{kind}: {body}");
    body
}

/// `work` waits for the only slot, its Run is stopped by `stop`, the slot frees:
/// `back` starts it, says so, and the Run ends with no other gesture.
async fn starts_once_brought_back(stop: &str, stopped: &str, back: &str) {
    let (daemon, _gates) = spawn_daemon().await;
    set_session_cap(&daemon, 1).await;
    let hold = create_run(&daemon, "hold").await;
    wait_node_status(&daemon, &hold, "holder", "running").await;
    let run_id = create_run(&daemon, "solo").await;
    wait_node_status(&daemon, &run_id, "work", "waiting").await;

    command(&daemon, &run_id, stop).await;
    wait_run_status(&daemon, &run_id, stopped).await;
    // Cancelled rather than let go: the cancel answers once its sweep passed
    // over `run_id`, while a Run reads `completed` before its own sweep ran, and
    // that one could start `work` just ahead of the command.
    command(&daemon, &hold, "cancel_run").await;

    let answer = command(&daemon, &run_id, back).await;
    assert_eq!(
        answer,
        serde_json::json!({ "ok": true, "run_status": "running", "spawned": [{ "node_id": "work", "iter": 1 }] })
    );
    let run = wait_run_ended(&daemon, &run_id).await;
    assert_eq!(run["status"], "completed", "{run}");
}

#[tokio::test]
async fn a_node_waiting_in_a_paused_run_starts_on_resume() {
    starts_once_brought_back("pause_run", "paused", "resume_run").await;
}

#[tokio::test]
async fn a_node_waiting_in_a_cancelled_run_starts_on_reopen() {
    starts_once_brought_back("cancel_run", "halted", "reopen_run").await;
}

/// Wait until the watcher announced the `files` the creation of `run_id` wrote,
/// about a second late: each one advances the Run, and could give the only slot
/// to another node between the Reopen and the launch it answers.
pub async fn wait_creation_announced(daemon: &TestDaemon, run_id: &str, files: usize) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let log = events(daemon, run_id).await;
        let announced = log.iter().filter(|e| e["kind"] == "pipeline_modified");
        if announced.count() >= files {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the watcher never announced the {files} files of {run_id}: {log:#?}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// The cancel itself frees the slot, held by `slow`. On Reopen, `work` starts
/// at the lap it waited for, before `slow`, which the Reopen launches again.
#[tokio::test]
async fn a_node_waiting_at_lap_2_of_a_cancelled_run_starts_at_lap_2_on_reopen() {
    let (daemon, gates) = spawn_daemon().await;
    set_session_cap(&daemon, 20).await;
    let run_id = create_run(&daemon, "loop-lap").await;
    wait_node_status(&daemon, &run_id, "judge", "running").await;
    wait_node_status(&daemon, &run_id, "slow", "running").await;
    // `pipeline.yaml` and the scripts of `work`, `judge` and `slow`.
    wait_creation_announced(&daemon, &run_id, 4).await;
    set_session_cap(&daemon, 1).await;
    open(&gates, "judge");
    wait_node_status(&daemon, &run_id, "work", "waiting").await;

    command(&daemon, &run_id, "cancel_run").await;
    wait_run_status(&daemon, &run_id, "halted").await;
    open(&gates, "slow");
    let before = events(&daemon, &run_id).await;
    assert_eq!(position(&before, "node_started", "work", 2), None);

    let answer = command(&daemon, &run_id, "reopen_run").await;
    // First, not alone: should lap 2 end at once, its slot goes to `slow`.
    assert_eq!(
        answer["spawned"][0],
        serde_json::json!({ "node_id": "work", "iter": 2 }),
        "{answer}, log: {:#?}",
        events(&daemon, &run_id).await
    );
    let run = wait_run_ended(&daemon, &run_id).await;
    assert_eq!(run["status"], "completed", "{run}");

    let log = events(&daemon, &run_id).await;
    let laps: Vec<_> = log
        .iter()
        .filter(|e| e["kind"] == "node_started" && e["node_id"] == "work")
        .map(|e| e["iter"].as_i64().unwrap())
        .collect();
    assert_eq!(laps, [1, 2], "{log:#?}");
}
