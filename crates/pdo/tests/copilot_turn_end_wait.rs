//! Layer 3a — CORE-498 (story CORE-485, ADR-0113): under `copilot`, whose turn
//! end no hook reports, the liveness sweep declares the `turn_ended` wait of an
//! interactive node, unless background work is open, over a real daemon.
//!
//! - a journal whose turn ended while a background shell runs leaves the node
//!   `running`;
//! - once the shell's end woke the agent and it ended its turn, one sweep turns
//!   the interactive node `awaiting_user` (`turn_ended`), never the
//!   non-interactive one;
//! - the agent taking up a turn again lifts it (CORE-495), and a sweep on that
//!   turn in flight declares nothing again.
//!
//! The nodes run `sleep`, not a real `copilot`: the event journal is planted
//! where the sweep resolves it (`<home>/.copilot/session-state/<session>/`, the
//! daemon's home being the tempdir), shaped on `copilot`'s journal schema. The
//! journal -> verdict half is layer 1 (`copilot_background`, `turn_end_wait`).

use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::common::TestDaemon;
use crate::declared_wait::{create_run, get_json, git_init_with_commit, wait_node_status};

const PIPELINE: &str = "copilot-wait";
const PIPELINE_YAML: &str = r#"name: copilot-wait
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: chat
    name: chat
    type: agent
    interactive: true
    pin_harness: copilot
    isolated_worktree: false
    inputs:
      - name: task
    outputs:
      - name: result
    view: { x: 200, y: 60 }
  - id: plain
    name: plain
    type: agent
    pin_harness: copilot
    isolated_worktree: false
    inputs:
      - name: task
    outputs:
      - name: result
    view: { x: 200, y: 200 }
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: chat, port: task }
  - source: { node: start, port: user_prompt }
    target: { node: plain, port: task }
  - source: { node: chat, port: result }
    target: { node: end, port: result }
"#;

/// A background shell launched, then a turn that ended on a text.
const LAUNCHED: &str =
    include_str!("../../pdo-harness/tests/fixtures/background_work/copilot_shell_launched.jsonl");
/// The shell's end wakes the agent, which ends its turn on a question.
const COMPLETED: &str =
    include_str!("../../pdo-harness/tests/fixtures/background_work/copilot_shell_completed.jsonl");
const TURN_START: &str = r#"{"type":"assistant.turn_start","data":{"turnId":"2"}}"#;

fn seed(repo: &Path) -> anyhow::Result<()> {
    let pipelines = repo.join(".pdo").join("pipelines");
    let prompts = pipelines.join(format!("{PIPELINE}.prompts"));
    std::fs::create_dir_all(&prompts)?;
    std::fs::write(pipelines.join(format!("{PIPELINE}.yaml")), PIPELINE_YAML)?;
    std::fs::write(prompts.join("chat.md"), "You talk.\n")?;
    std::fs::write(prompts.join("plain.md"), "You work.\n")?;
    git_init_with_commit(repo)
}

fn settled() -> Duration {
    pdo_run::application::stale::detector::TURN_END_QUIET_PERIOD + Duration::from_secs(30)
}

/// Plant `node`'s copilot event journal under the daemon's home, last written
/// `age` ago.
async fn plant_journal(daemon: &TestDaemon, run_id: &str, node: &str, text: &str, age: Duration) {
    let sid = daemon.pinned_session_id(run_id, node).await;
    let dir = daemon.repo_root().join(".copilot/session-state").join(sid);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("events.jsonl");
    std::fs::write(&path, text).unwrap();
    filetime::set_file_mtime(
        &path,
        filetime::FileTime::from_system_time(SystemTime::now() - age),
    )
    .unwrap();
}

async fn node_events(daemon: &TestDaemon, run_id: &str, node: &str) -> Vec<serde_json::Value> {
    let events = get_json(daemon, &format!("/runs/{run_id}/events")).await;
    events
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["node_id"] == node)
        .cloned()
        .collect()
}

fn count(events: &[serde_json::Value], kind: &str) -> usize {
    events.iter().filter(|e| e["kind"] == kind).count()
}

#[tokio::test]
async fn the_sweep_declares_the_copilot_turn_end_wait_once_the_background_work_ended() {
    if std::process::Command::new("tmux")
        .arg("-V")
        .output()
        .is_err()
    {
        eprintln!("tmux not on PATH — skipping");
        return;
    }
    let daemon = TestDaemon::spawn_with_home_override(seed, Some("exec sleep 600".into()))
        .await
        .unwrap();
    let run_id = create_run(&daemon, PIPELINE, None).await;
    wait_node_status(&daemon, &run_id, "chat", "running").await;
    wait_node_status(&daemon, &run_id, "plain", "running").await;

    // The turn ended on an open background shell: the agent waits on it.
    plant_journal(&daemon, &run_id, "chat", LAUNCHED, settled()).await;
    daemon.run_stale_detection_tick().await;
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["chat"]["status"], "running", "{run}");
    assert_eq!(
        count(
            &node_events(&daemon, &run_id, "chat").await,
            "node_awaiting_user"
        ),
        0
    );

    // The shell's end woke it, it ended its turn on a question: the wait.
    let woken = format!("{LAUNCHED}{COMPLETED}");
    plant_journal(&daemon, &run_id, "chat", &woken, settled()).await;
    plant_journal(&daemon, &run_id, "plain", &woken, settled()).await;
    daemon.run_stale_detection_tick().await;
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "awaiting_user", "{run}");
    assert_eq!(run["nodes"]["chat"]["status"], "awaiting_user", "{run}");
    assert_eq!(run["nodes"]["chat"]["awaiting"]["cause"], "turn_ended");
    assert_eq!(run["nodes"]["plain"]["status"], "running", "{run}");

    // A sweep on the same turn end declares nothing more.
    daemon.run_stale_detection_tick().await;
    assert_eq!(
        count(
            &node_events(&daemon, &run_id, "chat").await,
            "node_awaiting_user"
        ),
        1
    );

    // The agent takes up a turn again: the wait lifts, and a turn in flight
    // declares nothing.
    tokio::time::sleep(Duration::from_millis(20)).await;
    let working = format!("{woken}{TURN_START}\n");
    plant_journal(&daemon, &run_id, "chat", &working, Duration::ZERO).await;
    daemon.run_stale_detection_tick().await;
    daemon.run_stale_detection_tick().await;
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["chat"]["status"], "running", "{run}");
    let chat = node_events(&daemon, &run_id, "chat").await;
    assert_eq!(count(&chat, "node_awaiting_user"), 1, "{chat:#?}");
    assert!(chat
        .iter()
        .any(|e| e["kind"] == "node_resumed" && e["payload"]["source"] == "agent_resumed"));
}
