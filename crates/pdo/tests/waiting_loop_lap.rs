//! CORE-661: a loop node throttled into `waiting` by the session cap at lap 2 or
//! later starts once a slot frees, and its Run ends.
//!
//! `node_waiting` opens no iteration row (CORE-527: the lap has not started), and
//! the post-fold reconciliation used to reset the node's `iter` to its last row:
//! lap 1, completed. Every re-drive then asked to start lap 1 again, the guard
//! refused it, and the Run stayed `running` for good.
//!
//! Real daemon, real `script` nodes, every lap really run. The cap is set
//! through the **stored** tier (`PUT /settings`), never `PDO_SESSION_CAP`: the
//! env var is process-global and would race every sibling test. Nodes that must
//! hold a slot block on a gate file the test opens, so no step hangs on a sleep.

use std::path::Path;

use crate::common::flow::{create_run, git_init, wait_node_status, wait_run};
use crate::common::{ensure_pdo_on_path, TestDaemon};

/// `start` feeds `work` and `slow`; `work` and `judge` turn a bounded loop
/// (`judge` FAIL on lap 1, PASS on lap 2); `slow` holds a slot until its gate
/// opens.
const LOOP_YAML: &str = r#"name: loop-lap
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: work, name: work, type: script, outputs: [{ name: code }] }
  - { id: judge, name: judge, type: script, outputs: [{ name: review }] }
  - { id: slow, name: slow, type: script, outputs: [{ name: note }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: work, port: task }
  - source: { node: start, port: user_prompt }
    target: { node: slow, port: task }
  - source: { node: work, port: code }
    target: { node: judge, port: code }
  - source: { node: judge, port: review }
    target: { node: work, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: judge, port: review }
    target: { node: end, port: result }
    when: { verdict: { eq: PASS } }
  - source: { node: slow, port: note }
    target: { node: end, port: result }
loops:
  - { id: work_loop, kind: bounded, members: [work, judge], max_iter: 3 }
"#;

/// `build`, then `test` and `lint` side by side, then `judge` (FAIL on lap 1).
const FAN_YAML: &str = r#"name: fan-lap
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: build, name: build, type: script, outputs: [{ name: code }] }
  - { id: test, name: test, type: script, outputs: [{ name: report }] }
  - { id: lint, name: lint, type: script, outputs: [{ name: report }] }
  - { id: judge, name: judge, type: script, outputs: [{ name: review }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: build, port: task }
  - source: { node: build, port: code }
    target: { node: test, port: code }
  - source: { node: build, port: code }
    target: { node: lint, port: code }
  - source: { node: test, port: report }
    target: { node: judge, port: tests }
  - source: { node: lint, port: report }
    target: { node: judge, port: lint }
  - source: { node: judge, port: review }
    target: { node: build, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: judge, port: review }
    target: { node: end, port: result }
    when: { verdict: { eq: PASS } }
loops:
  - { id: fan_loop, kind: bounded, members: [build, test, lint, judge], max_iter: 3 }
"#;

/// One blocking node: holds a session slot until its gate opens.
pub const HOLD_YAML: &str = r#"name: hold
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: holder, name: holder, type: script, outputs: [{ name: note }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: holder, port: task }
  - source: { node: holder, port: note }
    target: { node: end, port: result }
"#;

/// A script that writes `port`, after `wait` (a shell line, may be empty).
pub fn script(wait: &str, port: &str, body: &str) -> String {
    let env = format!("PDO_OUTPUT_{}", port.to_uppercase());
    format!("#!/usr/bin/env bash\nset -euo pipefail\n{wait}\n{body} > \"${env}\"\n")
}

/// Block until `<gates>/<name>` exists.
pub fn gate(gates: &Path, name: &str) -> String {
    let file = gates.join(name);
    format!("while [ ! -f '{}' ]; do sleep 0.1; done", file.display())
}

/// FAIL on lap 1, PASS from lap 2 on.
const VERDICT: &str = "if [ \"$PDO_NODE_ITER\" -ge 2 ]; then v=PASS; else v=FAIL; fi\n\
    printf -- '---\\nverdict: %s\\n---\\nreview %s\\n' \"$v\" \"$PDO_NODE_ITER\"";
pub const PLAIN: &str = "printf 'lap %s\\n' \"$PDO_NODE_ITER\"";

pub fn write_pipeline(repo: &Path, name: &str, yaml: &str, scripts: &[(&str, String)]) {
    let pipelines = repo.join(".pdo").join("pipelines");
    let prompts = pipelines.join(format!("{name}.prompts"));
    std::fs::create_dir_all(&prompts).unwrap();
    std::fs::write(pipelines.join(format!("{name}.yaml")), yaml).unwrap();
    for (node, body) in scripts {
        std::fs::write(prompts.join(format!("{node}.md")), body).unwrap();
    }
}

pub fn seed(repo: &Path, gates: &Path) -> anyhow::Result<()> {
    // `judge` waits for its gate on lap 1 only: the test sets the cap meanwhile.
    let judge_wait = format!(
        "if [ \"$PDO_NODE_ITER\" = 1 ]; then {}; fi",
        gate(gates, "judge")
    );
    write_pipeline(
        repo,
        "loop-lap",
        LOOP_YAML,
        &[
            ("work", script("", "code", PLAIN)),
            ("judge", script(&judge_wait, "review", VERDICT)),
            ("slow", script(&gate(gates, "slow"), "note", PLAIN)),
        ],
    );
    // `test` and `lint` last long enough that one is throttled while the other
    // still holds the last slot, on every lap.
    write_pipeline(
        repo,
        "fan-lap",
        FAN_YAML,
        &[
            ("build", script("", "code", PLAIN)),
            ("test", script("sleep 1", "report", PLAIN)),
            ("lint", script("sleep 1", "report", PLAIN)),
            ("judge", script("", "review", VERDICT)),
        ],
    );
    write_pipeline(
        repo,
        "hold",
        HOLD_YAML,
        &[("holder", script(&gate(gates, "holder"), "note", PLAIN))],
    );
    git_init(repo)
}

pub async fn set_session_cap(daemon: &TestDaemon, cap: u32) {
    let resp = reqwest::Client::new()
        .put(format!("{}/settings", daemon.url()))
        .json(&serde_json::json!({ "session_cap": cap }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "PUT /settings session_cap={cap}");
}

async fn spawn_daemon() -> (TestDaemon, tempfile::TempDir) {
    ensure_pdo_on_path();
    let gates = tempfile::tempdir().unwrap();
    let gates_path = gates.path().to_path_buf();
    let daemon = TestDaemon::spawn(move |repo| seed(repo, &gates_path))
        .await
        .unwrap();
    (daemon, gates)
}

pub fn open(gates: &tempfile::TempDir, name: &str) {
    std::fs::write(gates.path().join(name), "").unwrap();
}

pub async fn events(daemon: &TestDaemon, run_id: &str) -> Vec<serde_json::Value> {
    daemon
        .get_json(&format!("/runs/{run_id}/events"))
        .await
        .as_array()
        .unwrap()
        .clone()
}

/// The position of the first event `kind` of `node` at lap `iter`, if any.
pub fn position(events: &[serde_json::Value], kind: &str, node: &str, iter: i64) -> Option<usize> {
    events
        .iter()
        .position(|e| e["kind"] == kind && e["node_id"] == node && e["iter"] == iter)
}

pub async fn wait_run_ended(daemon: &TestDaemon, run_id: &str) -> serde_json::Value {
    wait_run(daemon, run_id, "the Run ends", |run| {
        ["completed", "failed", "awaiting_user", "halted"]
            .contains(&run["status"].as_str().unwrap_or(""))
    })
    .await
}

#[tokio::test]
async fn a_loop_node_waiting_at_lap_2_starts_when_a_slot_frees() {
    let (daemon, gates) = spawn_daemon().await;
    set_session_cap(&daemon, 20).await;
    let run_id = create_run(&daemon, "loop-lap").await;

    // Lap 1: `judge` and `slow` each hold a slot; the cap drops to 1 under them.
    wait_node_status(&daemon, &run_id, "judge", "running").await;
    wait_node_status(&daemon, &run_id, "slow", "running").await;
    set_session_cap(&daemon, 1).await;

    // `judge` says FAIL: `work` lap 2 finds no slot (`slow` holds the only one).
    open(&gates, "judge");
    let run = wait_node_status(&daemon, &run_id, "work", "waiting").await;
    assert_eq!(run["nodes"]["work"]["iter"], 2, "waits for lap 2: {run}");
    let log = events(&daemon, &run_id).await;
    assert!(
        position(&log, "node_waiting", "work", 2).is_some(),
        "no node_waiting work #2: {log:#?}"
    );

    // `slow` ends and frees the slot: lap 2 starts, `judge` says PASS.
    open(&gates, "slow");
    let run = wait_run_ended(&daemon, &run_id).await;
    assert_eq!(run["status"], "completed", "{run}");
    let log = events(&daemon, &run_id).await;
    let freed = position(&log, "node_completed", "slow", 1).expect("slow ends");
    let started = position(&log, "node_started", "work", 2).expect("work lap 2 starts");
    assert!(
        started > freed,
        "work#2 at #{started}, slow done at #{freed}"
    );
}

#[tokio::test]
async fn a_loop_with_two_parallel_nodes_waits_and_ends() {
    let (daemon, gates) = spawn_daemon().await;
    set_session_cap(&daemon, 2).await;

    // Another Run holds one of the two slots for the whole test.
    let hold = create_run(&daemon, "hold").await;
    wait_node_status(&daemon, &hold, "holder", "running").await;

    let run_id = create_run(&daemon, "fan-lap").await;
    let run = wait_run_ended(&daemon, &run_id).await;
    assert_eq!(run["status"], "completed", "{run}");

    // Lap 2 really throttled one of the two parallel nodes, then started it.
    let log = events(&daemon, &run_id).await;
    let throttled = ["test", "lint"]
        .into_iter()
        .find(|node| position(&log, "node_waiting", node, 2).is_some())
        .unwrap_or_else(|| panic!("neither test nor lint waited at lap 2: {log:#?}"));
    let waited = position(&log, "node_waiting", throttled, 2).unwrap();
    let started = position(&log, "node_started", throttled, 2)
        .unwrap_or_else(|| panic!("{throttled} lap 2 never started: {log:#?}"));
    assert!(
        started > waited,
        "{throttled}#2 started at #{started}, waited at #{waited}"
    );

    open(&gates, "holder");
    let held = wait_run_ended(&daemon, &hold).await;
    assert_eq!(held["status"], "completed", "{held}");
}
