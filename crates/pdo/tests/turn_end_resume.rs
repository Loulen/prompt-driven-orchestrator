//! Layer 3a — CORE-495 (ADR-0113 §3): the wait a turn end declared lifts by
//! itself when the agent takes up a turn again on its own, over a real daemon
//! and its real liveness sweep.
//!
//! - an interactive node waiting on its turn end (`turn_ended`) whose
//!   transcript shows a new turn at work (woken by a `<task-notification>`) is
//!   `running` again after one sweep, its Run too, through a `node_resumed` of
//!   source `agent_resumed`;
//! - so does a transcript that shows, after the wait, background work still
//!   open (CORE-532: the turn end was read in a copy a beat late);
//! - a turn still ended lifts nothing;
//! - a wait the agent declared (`pdo wait-user`) keeps its question, whatever
//!   the agent does next.
//!
//! The node runs `sleep`, not a real `claude`: the transcript is planted where
//! the sweep resolves it (the daemon's home is the tempdir). The transcript ->
//! verdict half is layer 1 (`pdo_harness` probes, `stale::turn_resume`).

use std::time::Duration;

use crate::common::TestDaemon;
use crate::declared_wait::{
    create_run, get_json, seed, turn_ended, wait_node_status, wait_user, PARENT,
};

use crate::turn_end_background_work::long_reads;

const NODE: &str = "worker";

/// A real Claude Code turn that ended.
const TURN_ENDED: &str =
    include_str!("../../pdo-harness/tests/fixtures/turn_state/turn_ended.jsonl");
/// What Claude Code appends when a background job's end wakes the agent.
const WOKEN: &str = r#"{"type":"user","message":{"role":"user","content":"<task-notification><status>completed</status></task-notification>"}}"#;

async fn daemon_with_waiting_node() -> Option<(TestDaemon, String)> {
    if std::process::Command::new("tmux")
        .arg("-V")
        .output()
        .is_err()
    {
        eprintln!("tmux not on PATH — skipping");
        return None;
    }
    let daemon = TestDaemon::spawn_with_home_override(seed, Some("exec sleep 600".into()))
        .await
        .unwrap();
    let run_id = create_run(&daemon, PARENT, None).await;
    wait_node_status(&daemon, &run_id, NODE, "running").await;
    Some((daemon, run_id))
}

/// Plant the node's Claude Code transcript, written now: after the wait.
async fn plant_transcript(daemon: &TestDaemon, run_id: &str, contents: &str) {
    // The declaration's timestamp is in milliseconds: never the same instant.
    tokio::time::sleep(Duration::from_millis(20)).await;
    let home = daemon.repo_root();
    let worktree = home.join(".pdo/runs").join(run_id).join("worktree");
    let dir =
        home.join(".claude/projects")
            .join(pdo_harness::claude_transcript::encode_working_dir(
                &worktree,
            ));
    std::fs::create_dir_all(&dir).unwrap();
    let sid = daemon.pinned_session_id(run_id, NODE).await;
    std::fs::write(dir.join(format!("{sid}.jsonl")), contents).unwrap();
}

async fn resumed_sources(daemon: &TestDaemon, run_id: &str) -> Vec<String> {
    let events = get_json(daemon, &format!("/runs/{run_id}/events")).await;
    events
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "node_resumed")
        .filter_map(|e| e["payload"]["source"].as_str().map(String::from))
        .collect()
}

#[tokio::test]
async fn the_turn_end_wait_lifts_when_the_agent_resumes_on_its_own() {
    let Some((daemon, run_id)) = daemon_with_waiting_node().await else {
        return;
    };
    let (status, body) = turn_ended(&daemon, &run_id, NODE).await;
    assert_eq!(status, 200, "{body}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "awaiting_user", "{run}");
    assert_eq!(run["nodes"][NODE]["awaiting"]["cause"], "turn_ended");

    plant_transcript(&daemon, &run_id, &format!("{TURN_ENDED}\n{WOKEN}\n")).await;
    daemon.run_stale_detection_tick().await;

    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"][NODE]["status"], "running", "{run}");
    assert!(run["nodes"][NODE]["awaiting"].is_null(), "{run}");
    assert_eq!(run["status"], "running", "{run}");
    assert_eq!(resumed_sources(&daemon, &run_id).await, ["agent_resumed"]);

    // A second sweep finds no wait to lift: one lift, not one per tick.
    daemon.run_stale_detection_tick().await;
    assert_eq!(resumed_sources(&daemon, &run_id).await, ["agent_resumed"]);
}

/// CORE-532: the turn end was read in a copy of the transcript a beat late (a
/// Runner's mirror) that did not hold the background command launched just
/// before it yet; the copy caught up, the next sweep lifts the wait.
#[tokio::test]
async fn background_work_seen_open_after_the_turn_end_lifts_its_wait() {
    let Some((daemon, run_id)) = daemon_with_waiting_node().await else {
        return;
    };
    plant_transcript(&daemon, &run_id, TURN_ENDED).await;
    let (status, body) = turn_ended(&daemon, &run_id, NODE).await;
    assert_eq!(status, 200, "{body}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(
        run["nodes"][NODE]["awaiting"]["cause"], "turn_ended",
        "{run}"
    );

    let launched =
        include_str!("../../pdo-harness/tests/fixtures/background_work/bash_launched.jsonl");
    plant_transcript(
        &daemon,
        &run_id,
        // Far from the end: the tail alone does not show it (CORE-740).
        &format!("{TURN_ENDED}\n{launched}{}{TURN_ENDED}", long_reads()),
    )
    .await;
    daemon.run_stale_detection_tick().await;

    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"][NODE]["status"], "running", "{run}");
    assert_eq!(run["status"], "running", "{run}");
    assert_eq!(resumed_sources(&daemon, &run_id).await, ["agent_resumed"]);
}

#[tokio::test]
async fn a_turn_still_ended_lifts_nothing() {
    let Some((daemon, run_id)) = daemon_with_waiting_node().await else {
        return;
    };
    let (status, body) = turn_ended(&daemon, &run_id, NODE).await;
    assert_eq!(status, 200, "{body}");

    plant_transcript(&daemon, &run_id, TURN_ENDED).await;
    daemon.run_stale_detection_tick().await;

    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"][NODE]["status"], "awaiting_user", "{run}");
    assert_eq!(run["nodes"][NODE]["awaiting"]["cause"], "turn_ended");
    assert!(resumed_sources(&daemon, &run_id).await.is_empty());
}

#[tokio::test]
async fn a_wait_the_agent_declared_is_never_lifted_by_its_resumption() {
    let Some((daemon, run_id)) = daemon_with_waiting_node().await else {
        return;
    };
    let (status, body) = wait_user(&daemon, &run_id, NODE, Some("A or B?")).await;
    assert_eq!(status, 200, "{body}");

    plant_transcript(&daemon, &run_id, &format!("{TURN_ENDED}\n{WOKEN}\n")).await;
    daemon.run_stale_detection_tick().await;

    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"][NODE]["status"], "awaiting_user", "{run}");
    assert_eq!(run["nodes"][NODE]["awaiting"]["cause"], "declared");
    assert_eq!(run["awaiting_reason"], "A or B?");
    assert!(resumed_sources(&daemon, &run_id).await.is_empty());
}
