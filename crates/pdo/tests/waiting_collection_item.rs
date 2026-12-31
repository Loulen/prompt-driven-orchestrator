//! CORE-675: a collection at the session cap. Each item takes a slot of its own;
//! one that finds none waits, then starts, and the items at work complete
//! meanwhile.
//!
//! Real daemon, real `script` nodes, as in `waiting_loop_lap.rs`: each item
//! holds its slot until the test opens its gate.

use std::path::Path;

use crate::common::flow::{create_run, git_init, wait_node_status, wait_run};
use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::waiting_loop_lap::{
    gate, open, script, set_session_cap, wait_run_ended, write_pipeline, HOLD_YAML, PLAIN,
};

const FANOUT_YAML: &str = r#"name: fanout
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: planner, name: planner, type: script, outputs: [{ name: plan }] }
  - { id: item, name: item, type: script, outputs: [{ name: note }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: planner, port: task }
  - source: { node: planner, port: plan }
    target: { node: item, port: plan }
  - source: { node: item, port: note }
    target: { node: end, port: result }
loops:
  - { id: fan, kind: collection, over: topics, members: [item] }
"#;

fn seed(repo: &Path, gates: &Path, topics: &str) -> anyhow::Result<()> {
    let plan = format!("printf -- '---\\ntopics: [{topics}]\\n---\\nplan\\n'");
    // Each item its own gate: `item-1`, `item-2`...
    let own_gate = format!(
        "while [ ! -f \"{}/item-$PDO_NODE_ITER\" ]; do sleep 0.1; done",
        gates.display()
    );
    let item = script(&own_gate, "note", PLAIN);
    write_pipeline(
        repo,
        "fanout",
        FANOUT_YAML,
        &[("planner", script("", "plan", &plan)), ("item", item)],
    );
    let holder = script(&gate(gates, "holder"), "note", PLAIN);
    write_pipeline(repo, "hold", HOLD_YAML, &[("holder", holder)]);
    git_init(repo)
}

async fn daemon_with(topics: &'static str) -> (TestDaemon, tempfile::TempDir) {
    ensure_pdo_on_path();
    let gates = tempfile::tempdir().unwrap();
    let path = gates.path().to_path_buf();
    let daemon = TestDaemon::spawn(move |repo| seed(repo, &path, topics))
        .await
        .unwrap();
    set_session_cap(&daemon, 2).await;
    (daemon, gates)
}

/// The items of the Run at `status`, by lap.
fn items(run: &serde_json::Value, status: &str) -> Vec<i64> {
    let rows = run["nodes"]["item"]["iterations"].as_array();
    rows.into_iter()
        .flatten()
        .filter(|row| row["status"] == status)
        .map(|row| row["iter"].as_i64().unwrap())
        .collect()
}

async fn wait_items(daemon: &TestDaemon, run_id: &str, at_work: &[i64], waiting: &[i64]) {
    let what = format!("items {at_work:?} at work, {waiting:?} waiting");
    wait_run(daemon, run_id, &what, |run| {
        items(run, "running") == at_work && items(run, "waiting") == waiting
    })
    .await;
}

async fn live_sessions(daemon: &TestDaemon) -> i64 {
    daemon.get_json("/sessions").await["live"].as_i64().unwrap()
}

#[tokio::test]
async fn an_item_waits_for_the_last_slot_and_the_run_completes() {
    let (daemon, gates) = daemon_with("a, b").await;
    let hold = create_run(&daemon, "hold").await;
    wait_node_status(&daemon, &hold, "holder", "running").await;

    let run_id = create_run(&daemon, "fanout").await;
    wait_items(&daemon, &run_id, &[1], &[2]).await;

    // Item 1 calls `pdo complete` while item 2 waits: accepted, item 2 starts.
    open(&gates, "item-1");
    wait_items(&daemon, &run_id, &[2], &[]).await;
    open(&gates, "item-2");
    let run = wait_run_ended(&daemon, &run_id).await;
    assert_eq!(run["status"], "completed", "{run}");

    open(&gates, "holder");
    wait_run_ended(&daemon, &hold).await;
}

#[tokio::test]
async fn a_collection_and_another_run_never_exceed_the_cap() {
    let (daemon, gates) = daemon_with("a, b, c, d, e").await;
    let run_id = create_run(&daemon, "fanout").await;
    wait_items(&daemon, &run_id, &[1, 2], &[3, 4, 5]).await;
    assert_eq!(live_sessions(&daemon).await, 2);
    let hold = create_run(&daemon, "hold").await;
    wait_node_status(&daemon, &hold, "holder", "waiting").await;

    // The other Run may be served first: its gate is open, so it gives the slot
    // back at once, and item 3 has it next whatever the order.
    open(&gates, "holder");
    open(&gates, "item-1");
    wait_items(&daemon, &run_id, &[2, 3], &[4, 5]).await;
    assert_eq!(live_sessions(&daemon).await, 2);

    for gate in ["item-2", "item-3", "item-4", "item-5"] {
        open(&gates, gate);
    }
    for id in [&run_id, &hold] {
        let run = wait_run_ended(&daemon, id).await;
        assert_eq!(run["status"], "completed", "{run}");
    }
}
