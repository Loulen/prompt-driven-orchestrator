//! A route forced to a node whose next node already ran is refused, by the API and
//! by the CLI: the log does not move, and the node starts by hand.
//!
//! Real daemon, real `script` nodes, real `pdo` CLI.

use std::path::Path;

use serde_json::{json, Value};

use crate::cli_operator::pdo;
use crate::common::flow::{
    create_run, git_init, post_json, wait_node_status, wait_run, write_pipeline,
};
use crate::common::{ensure_pdo_on_path, TestDaemon};

/// The loop of `review` never says PASS, so `ship` runs with `docs` alone.
const SHIP: &str = r#"name: late
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: build, name: build, type: script, outputs: [{ name: out }] }
  - { id: review, name: review, type: script, outputs: [{ name: out }] }
  - { id: docs, name: docs, type: script, outputs: [{ name: out }] }
  - { id: pub, name: Publish, type: script, outputs: [{ name: out }] }
  - { id: ship, name: Ship, type: script, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: build, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: docs, port: task } }
  - { source: { node: build, port: out }, target: { node: review, port: code } }
  - { source: { node: review, port: out }, target: { node: build, port: review }, when: { verdict: { eq: FAIL } } }
  - { source: { node: review, port: out }, target: { node: pub, port: code }, when: { verdict: { eq: PASS } } }
  - { source: { node: pub, port: out }, target: { node: ship, port: published } }
  - { source: { node: docs, port: out }, target: { node: ship, port: docs } }
  - { source: { node: ship, port: out }, target: { node: end, port: result } }
loops:
  - { id: lp, kind: bounded, members: [build, review], max_iter: 1 }
"#;

fn seed(repo: &Path) -> anyhow::Result<()> {
    write_pipeline(repo, "late", SHIP)?;
    let prompts = repo.join(".pdo/pipelines/late.prompts");
    for node in ["build", "review", "docs", "pub", "ship"] {
        let script = "#!/usr/bin/env bash\nset -euo pipefail\n\
                      printf -- '---\\nverdict: FAIL\\n---\\n' > \"$PDO_OUTPUT_OUT\"\n";
        std::fs::write(prompts.join(format!("{node}.md")), script)?;
    }
    git_init(repo)
}

/// The Run's log, but `pipeline_modified`: the pipeline watcher appends it on its own
/// clock, when it notices late the files the Run's creation wrote.
async fn log_of(daemon: &TestDaemon, run_id: &str) -> Vec<Value> {
    let events = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    let mut log = events.as_array().unwrap().clone();
    log.retain(|e| e["kind"] != "pipeline_modified");
    log
}

#[tokio::test]
async fn a_route_whose_next_node_ran_is_refused_and_writes_nothing() {
    ensure_pdo_on_path();
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, "late").await;
    let waits = |run: &Value| {
        run["awaiting_reason_code"] == "region_exhausted"
            && run["nodes"]["ship"]["status"] == "completed"
    };
    let parked = wait_run(&daemon, &run_id, "out of laps, ship done", waits).await;
    assert_eq!(parked["nodes"]["pub"]["status"], "skipped", "{parked:#}");
    let log = log_of(&daemon, &run_id).await;
    let why = format!(
        "The route to 'Publish' (id pub) is refused: 'Ship' (id ship) already ran without it. \
         To run 'Publish', use its ▶ (pdo node start {run_id} pub)."
    );

    let route = json!({ "kind": "force_route", "from": "lp", "target": "pub" });
    let commands = format!("/runs/{run_id}/commands");
    let (status, answer) = post_json(&daemon, &commands, route).await;
    assert_eq!(status, 409, "{answer}");
    assert_eq!(
        answer,
        json!({ "error": "next_node_already_ran", "message": why, "already_ran": ["ship"] })
    );
    let line = ["run", "force-route", &run_id, "--from", "lp", "--to", "pub"];
    let said = pdo(&daemon, &line).await;
    assert_eq!(said.code, Some(1), "{}", said.stdout);
    assert!(said.stderr.contains(&why), "{}", said.stderr);

    assert_eq!(log_of(&daemon, &run_id).await, log);
    let after = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(after["status"], "awaiting_user", "{after:#}");
    assert_eq!(after["awaiting_reason"], parked["awaiting_reason"]);

    pdo(&daemon, &["node", "start", &run_id, "pub"]).await.ok();
    wait_node_status(&daemon, &run_id, "pub", "completed").await;
}
