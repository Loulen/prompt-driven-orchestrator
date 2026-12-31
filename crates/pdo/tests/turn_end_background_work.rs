//! Layer 3a — CORE-496 (ADR-0113 §1-2): a turn end while the agent's
//! background work is open neither declares the wait nor auto-completes the
//! node, over a real daemon.
//!
//! - an interactive node whose transcript shows a background command still
//!   running stays `running` on its turn end; once the command's end is in the
//!   transcript, the next turn end declares the wait (`turn_ended`);
//! - `pdo complete --auto` (`POST …/done` with `auto`) is refused, recoverable
//!   and with nothing recorded, while the work is open; granted once it ended;
//! - the sweep's turn-end auto-completion waits the same way;
//! - the work counts wherever its launch is in the transcript (CORE-740), far
//!   beyond the end of the file the turn's state is read in;
//! - a resume of the session closes the work launched before it, which the stop
//!   of the session killed, and none launched since.
//!
//! The node runs `sleep`, not a real `claude`: the transcript is planted where
//! the daemon resolves it (under its test home), cut from real Claude Code
//! transcripts. The transcript -> verdict half is layer 1 (`pdo_harness`
//! probes, `claude_background`).

use std::time::{Duration, SystemTime};

use crate::common::TestDaemon;
use crate::declared_wait::{
    create_run, get_json, seed, turn_ended, wait_node_status, CHILD, PARENT,
};

/// A background command launched, then a turn that ended on a text.
const LAUNCHED: &str =
    include_str!("../../pdo-harness/tests/fixtures/background_work/bash_launched.jsonl");
/// The notification of that command's end.
const COMPLETED: &str =
    include_str!("../../pdo-harness/tests/fixtures/background_work/bash_completed.jsonl");
const TURN_ENDED: &str =
    include_str!("../../pdo-harness/tests/fixtures/turn_state/turn_ended.jsonl");

fn open_work() -> String {
    format!("{LAUNCHED}{TURN_ENDED}")
}

fn ended_work() -> String {
    format!("{LAUNCHED}{COMPLETED}{TURN_ENDED}")
}

/// More than the 256 KiB the turn's state is read in, of `Read` calls and their
/// results: what an agent writes between a launch and the end of its turn.
pub(crate) fn long_reads() -> String {
    let content = "x".repeat(10_000);
    (0..30)
        .map(|i| {
            let call = serde_json::json!({
                "type": "assistant", "timestamp": "2026-12-07T11:51:00.000Z",
                "message": { "role": "assistant", "content": [{
                    "type": "tool_use", "id": format!("toolu_read_{i}"), "name": "Read",
                    "input": { "file_path": format!("/src/{i}.rs") },
                }] },
            });
            let result = serde_json::json!({
                "type": "user", "timestamp": "2026-12-07T11:51:01.000Z",
                "message": { "role": "user", "content": [{
                    "type": "tool_result", "tool_use_id": format!("toolu_read_{i}"),
                    "content": content,
                }] },
            });
            format!("{call}\n{result}\n")
        })
        .collect()
}

/// The work launched, then so much read that the launch is far from the end.
fn far_open_work() -> String {
    let text = format!("{LAUNCHED}{}{TURN_ENDED}", long_reads());
    let window = pdo_run::application::stale::detector::TRANSCRIPT_TAIL_BYTES as usize;
    assert!(text.len() - LAUNCHED.len() > window, "{}", text.len());
    text
}

fn far_ended_work() -> String {
    format!("{}{COMPLETED}{TURN_ENDED}", far_open_work())
}

fn tmux_available() -> bool {
    std::process::Command::new("tmux")
        .arg("-V")
        .output()
        .is_ok_and(|o| o.status.success())
}

pub(crate) async fn daemon_with_running(
    pipeline: &str,
    node: &str,
) -> Option<(TestDaemon, String)> {
    if !tmux_available() {
        eprintln!("tmux not on PATH — skipping");
        return None;
    }
    let daemon = TestDaemon::spawn_with_override(seed, Some("exec sleep 600".into()))
        .await
        .unwrap();
    let run_id = create_run(&daemon, pipeline, None).await;
    wait_node_status(&daemon, &run_id, node, "running").await;
    Some((daemon, run_id))
}

/// Plant the node's Claude Code transcript under the daemon's home, last
/// written `age` ago.
pub(crate) async fn plant_transcript(
    daemon: &TestDaemon,
    run_id: &str,
    node: &str,
    text: &str,
    age: Duration,
) {
    let worktree = daemon
        .repo_root()
        .join(".pdo/runs")
        .join(run_id)
        .join("worktree");
    let dir = daemon.home().join(".claude/projects").join(
        pdo_harness::claude_transcript::encode_working_dir(&worktree),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let sid = daemon.pinned_session_id(run_id, node).await;
    let path = dir.join(format!("{sid}.jsonl"));
    std::fs::write(&path, text).unwrap();
    filetime::set_file_mtime(
        &path,
        filetime::FileTime::from_system_time(SystemTime::now() - age),
    )
    .unwrap();
}

/// The `doer` node's declared `work` output, so only the background work
/// stands between it and its completion.
fn write_valid_outputs(daemon: &TestDaemon, run_id: &str) {
    let dir = daemon
        .repo_root()
        .join(".pdo/runs")
        .join(run_id)
        .join("worktree/.pdo/artifacts/doer/iter-1/work");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("output.md"), "# Work\nDone.").unwrap();
}

async fn event_kinds(daemon: &TestDaemon, run_id: &str) -> Vec<String> {
    let events = get_json(daemon, &format!("/runs/{run_id}/events")).await;
    events
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["kind"].as_str().map(String::from))
        .collect()
}

async fn autocomplete_turn_ends(daemon: &TestDaemon) {
    let resp = reqwest::Client::new()
        .put(format!("{}/settings", daemon.url()))
        .json(&serde_json::json!({ "autocomplete_turn_end": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
}

async fn auto_done(daemon: &TestDaemon, run_id: &str, node: &str) -> (u16, String) {
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/nodes/{node}/done", daemon.url()))
        .json(&serde_json::json!({ "iter": 1, "auto": true }))
        .send()
        .await
        .unwrap();
    (
        resp.status().as_u16(),
        resp.text().await.unwrap_or_default(),
    )
}

#[tokio::test]
async fn the_turn_end_declares_no_wait_until_the_background_work_ends() {
    let Some((daemon, run_id)) = daemon_with_running(PARENT, "worker").await else {
        return;
    };
    plant_transcript(&daemon, &run_id, "worker", &open_work(), Duration::ZERO).await;
    let (status, body) = turn_ended(&daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["declared"], false, "{body}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["worker"]["status"], "running", "{run}");
    assert_eq!(run["status"], "running", "{run}");
    assert!(!event_kinds(&daemon, &run_id)
        .await
        .iter()
        .any(|k| k == "node_awaiting_user"));

    plant_transcript(&daemon, &run_id, "worker", &ended_work(), Duration::ZERO).await;
    let (status, body) = turn_ended(&daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "awaiting_user", "{run}");
    assert_eq!(run["nodes"]["worker"]["awaiting"]["cause"], "turn_ended");
}

#[tokio::test]
async fn the_turn_end_completion_is_refused_while_background_work_is_open() {
    let Some((daemon, run_id)) = daemon_with_running(CHILD, "doer").await else {
        return;
    };
    write_valid_outputs(&daemon, &run_id);
    plant_transcript(&daemon, &run_id, "doer", &open_work(), Duration::ZERO).await;

    let (status, body) = auto_done(&daemon, &run_id, "doer").await;
    assert_eq!(status, 409, "{body}");
    let body: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["error"], "background_work_open");
    assert_eq!(body["recoverable"], true, "nothing failed: {body}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["doer"]["status"], "running", "{run}");
    let kinds = event_kinds(&daemon, &run_id).await;
    assert!(
        !kinds
            .iter()
            .any(|k| k == "node_auto_completed" || k == "node_failed" || k == "node_awaiting_user"),
        "nothing recorded: {kinds:?}"
    );

    plant_transcript(&daemon, &run_id, "doer", &ended_work(), Duration::ZERO).await;
    let (status, body) = auto_done(&daemon, &run_id, "doer").await;
    assert_eq!(status, 200, "{body}");
    assert!(event_kinds(&daemon, &run_id)
        .await
        .iter()
        .any(|k| k == "node_auto_completed"));
}

#[tokio::test]
async fn the_sweep_auto_completes_only_once_the_background_work_ended() {
    let Some((daemon, run_id)) = daemon_with_running(CHILD, "doer").await else {
        return;
    };
    autocomplete_turn_ends(&daemon).await;
    write_valid_outputs(&daemon, &run_id);
    let settled =
        pdo_run::application::stale::detector::TURN_END_QUIET_PERIOD + Duration::from_secs(30);

    plant_transcript(&daemon, &run_id, "doer", &open_work(), settled).await;
    daemon.run_stale_detection_tick().await;
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["doer"]["status"], "running", "{run}");
    assert!(!event_kinds(&daemon, &run_id)
        .await
        .iter()
        .any(|k| k == "node_auto_completed"));

    plant_transcript(&daemon, &run_id, "doer", &ended_work(), settled).await;
    daemon.run_stale_detection_tick().await;
    wait_node_status(&daemon, &run_id, "doer", "completed").await;
    assert!(event_kinds(&daemon, &run_id)
        .await
        .iter()
        .any(|k| k == "node_auto_completed"));
}

/// The background-work refusal comes before the guard of an interactive node:
/// a turn-end completion of an unreleased interactive node with open work
/// declares no `completion_not_released` wait.
#[tokio::test]
async fn an_interactive_node_at_work_gets_no_wait_from_its_turn_end_completion() {
    let Some((daemon, run_id)) = daemon_with_running(PARENT, "worker").await else {
        return;
    };
    plant_transcript(&daemon, &run_id, "worker", &open_work(), Duration::ZERO).await;
    let (status, body) = auto_done(&daemon, &run_id, "worker").await;
    assert_eq!(status, 409, "{body}");
    assert!(body.contains("background_work_open"), "{body}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["worker"]["status"], "running", "{run}");
    assert!(!event_kinds(&daemon, &run_id)
        .await
        .iter()
        .any(|k| k == "node_awaiting_user"));
}

/// The agent went back to work and launched background work again before the
/// sweep lifted its earlier turn-end wait: its next turn end lifts it.
#[tokio::test]
async fn a_turn_end_on_open_work_lifts_the_wait_an_earlier_turn_end_left() {
    let Some((daemon, run_id)) = daemon_with_running(PARENT, "worker").await else {
        return;
    };
    plant_transcript(&daemon, &run_id, "worker", TURN_ENDED, Duration::ZERO).await;
    let (status, body) = turn_ended(&daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["worker"]["awaiting"]["cause"], "turn_ended");

    plant_transcript(&daemon, &run_id, "worker", &open_work(), Duration::ZERO).await;
    let (status, body) = turn_ended(&daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "running", "{run}");
    assert!(run["nodes"]["worker"]["awaiting"].is_null(), "{run}");
    let events = get_json(&daemon, &format!("/runs/{run_id}/events")).await;
    assert!(events
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["kind"] == "node_resumed" && e["payload"]["source"] == "agent_resumed"));
}

/// CORE-740: the launch is further from the end of the transcript than the
/// tail the turn's state is read in.
#[tokio::test]
async fn work_launched_far_from_the_end_of_the_transcript_holds_the_wait_back() {
    let Some((daemon, run_id)) = daemon_with_running(PARENT, "worker").await else {
        return;
    };
    plant_transcript(&daemon, &run_id, "worker", &far_open_work(), Duration::ZERO).await;
    let (status, body) = turn_ended(&daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["declared"], false, "{body}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "running", "{run}");
    assert!(!event_kinds(&daemon, &run_id)
        .await
        .iter()
        .any(|k| k == "node_awaiting_user"));

    plant_transcript(
        &daemon,
        &run_id,
        "worker",
        &far_ended_work(),
        Duration::ZERO,
    )
    .await;
    let (status, body) = turn_ended(&daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "awaiting_user", "{run}");
    assert_eq!(run["nodes"]["worker"]["awaiting"]["cause"], "turn_ended");
}

/// The same launch, for both turn-end completions: the hook's and the sweep's.
#[tokio::test]
async fn work_launched_far_from_the_end_of_the_transcript_holds_the_completion_back() {
    let Some((daemon, run_id)) = daemon_with_running(CHILD, "doer").await else {
        return;
    };
    autocomplete_turn_ends(&daemon).await;
    write_valid_outputs(&daemon, &run_id);
    let settled =
        pdo_run::application::stale::detector::TURN_END_QUIET_PERIOD + Duration::from_secs(30);

    plant_transcript(&daemon, &run_id, "doer", &far_open_work(), settled).await;
    let (status, body) = auto_done(&daemon, &run_id, "doer").await;
    assert_eq!(status, 409, "{body}");
    assert!(body.contains("background_work_open"), "{body}");
    daemon.run_stale_detection_tick().await;
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["doer"]["status"], "running", "{run}");
    assert!(!event_kinds(&daemon, &run_id)
        .await
        .iter()
        .any(|k| k == "node_auto_completed"));

    plant_transcript(&daemon, &run_id, "doer", &far_ended_work(), settled).await;
    daemon.run_stale_detection_tick().await;
    wait_node_status(&daemon, &run_id, "doer", "completed").await;
    assert!(event_kinds(&daemon, &run_id)
        .await
        .iter()
        .any(|k| k == "node_auto_completed"));
}

/// The session of `worker` dies, its node is recovered: the same conversation
/// in a new session.
async fn stopped_then_resumed(daemon: &TestDaemon, run_id: &str) {
    let session = pdo_session::domain::names::node_session_name(run_id, "worker", 1);
    crate::common::tmux(&daemon.tmux_socket()).kill(&session);
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        daemon.run_stale_detection_tick().await;
        let run = get_json(daemon, &format!("/runs/{run_id}")).await;
        if run["nodes"]["worker"]["status"] == "interrupted" {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{run}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (status, body) = recover(daemon, run_id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["mechanism"], "reattach", "{body}");
    wait_node_status(daemon, run_id, "worker", "running").await;
}

pub(crate) async fn recover(daemon: &TestDaemon, run_id: &str) -> (u16, serde_json::Value) {
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/commands", daemon.url()))
        .json(&serde_json::json!({ "kind": "recover_node", "node_id": "worker", "iter": 1 }))
        .send()
        .await
        .unwrap();
    (resp.status().as_u16(), resp.json().await.unwrap())
}

/// A recovery asked while the session lives resumes nothing: the work the
/// session runs is still open.
#[tokio::test]
async fn a_recovery_refused_on_a_live_session_leaves_its_background_work_open() {
    let Some((daemon, run_id)) = daemon_with_running(PARENT, "worker").await else {
        return;
    };
    plant_transcript(&daemon, &run_id, "worker", &open_work(), Duration::ZERO).await;
    let (status, body) = recover(&daemon, &run_id).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "reattach_failed", "{body}");

    let (status, body) = turn_ended(&daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["declared"], false, "{body}");
}

/// Work launched before a resume of the session died with the session, and its
/// end may never be written: it no longer holds the turn end back.
#[tokio::test]
async fn a_resume_closes_the_background_work_launched_before_it() {
    let Some((daemon, run_id)) = daemon_with_running(PARENT, "worker").await else {
        return;
    };
    plant_transcript(&daemon, &run_id, "worker", &open_work(), Duration::ZERO).await;
    let (_, body) = turn_ended(&daemon, &run_id, "worker").await;
    assert_eq!(body["declared"], false, "{body}");

    stopped_then_resumed(&daemon, &run_id).await;
    let (status, body) = turn_ended(&daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "awaiting_user", "{run}");
    assert_eq!(run["nodes"]["worker"]["awaiting"]["cause"], "turn_ended");
}

#[tokio::test]
async fn work_launched_since_the_resume_holds_the_wait_back() {
    let Some((daemon, run_id)) = daemon_with_running(PARENT, "worker").await else {
        return;
    };
    plant_transcript(&daemon, &run_id, "worker", &open_work(), Duration::ZERO).await;
    stopped_then_resumed(&daemon, &run_id).await;

    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let since = LAUNCHED
        .replace("toolu_013KkJt8ek7Hyy4YnXuEaRxs", "toolu_since")
        .replace("bpbtuenrs", "bsince")
        .replace("2026-12-07T11:50:05.491Z", &now)
        .replace("2026-12-07T11:50:05.526Z", &now);
    assert_eq!(since.matches(&now).count(), 2, "both records dated now");
    let text = format!("{}{since}{TURN_ENDED}", open_work());
    plant_transcript(&daemon, &run_id, "worker", &text, Duration::ZERO).await;
    let (status, body) = turn_ended(&daemon, &run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["declared"], false, "{body}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "running", "{run}");
}
