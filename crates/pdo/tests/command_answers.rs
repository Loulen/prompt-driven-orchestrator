//! A command on the routing answers the state of its Run, `noop` only when nothing
//! changed; a loop closed by hand says it is closed and where to go on from; the
//! node after an empty collection reads that the list was empty (ADR-0025).
//!
//! Real daemon, real `script` nodes, real `pdo` CLI.

use std::path::Path;

use serde_json::{json, Value};

use crate::cli_operator::pdo;
use crate::common::flow::{
    create_run, git_init, post_json, wait_node_status, wait_run_status, write_pipeline,
};
use crate::common::{ensure_pdo_on_path, TestDaemon};

/// `rev`, named Review, always says FAIL, and waits for the file `go` first.
const REFUSED: &str = r#"name: refused
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: build, name: build, type: script, outputs: [{ name: out }] }
  - { id: rev, name: Review, type: script, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: build, port: task } }
  - { source: { node: build, port: out }, target: { node: rev, port: code } }
  - { source: { node: rev, port: out }, target: { node: build, port: review }, when: { verdict: { eq: FAIL } } }
  - { source: { node: rev, port: out }, target: { node: end, port: result }, when: { verdict: { eq: PASS } } }
loops:
  - { id: lp, kind: bounded, members: [build, rev], max_iter: 3 }
"#;

const NOBODY: &str = r#"name: nobody
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: list, name: list, type: script, outputs: [{ name: out, frontmatter: { topics: { type: list } } }] }
  - { id: item, name: item, type: script, outputs: [{ name: out }] }
  - { id: sum, name: sum, type: script, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: list, port: task } }
  - { source: { node: list, port: out }, target: { node: item, port: topic } }
  - { source: { node: item, port: out }, target: { node: sum, port: work } }
  - { source: { node: sum, port: out }, target: { node: end, port: result } }
loops:
  - { id: fan, kind: collection, over: topics, members: [item] }
"#;

fn seed(repo: &Path, dir: &Path) -> anyhow::Result<()> {
    let head = "#!/usr/bin/env bash\nset -euo pipefail\n";
    let says = |text: &str| format!("{head}printf -- '{text}' > \"$PDO_OUTPUT_OUT\"\n");
    let held = format!(
        "{head}while [ ! -f '{}/go' ]; do sleep 0.1; done\n\
         printf -- '---\\nverdict: FAIL\\n---\\n' > \"$PDO_OUTPUT_OUT\"\n",
        dir.display()
    );
    write_pipeline(repo, "refused", REFUSED)?;
    write_pipeline(repo, "nobody", NOBODY)?;
    for (node, script) in [
        ("refused.prompts/build", says("built\\n")),
        ("refused.prompts/rev", held),
        ("nobody.prompts/list", says("---\\ntopics: []\\n---\\n")),
        ("nobody.prompts/item", says("item\\n")),
        ("nobody.prompts/sum", says("sum\\n")),
    ] {
        std::fs::write(repo.join(format!(".pdo/pipelines/{node}.md")), script)?;
    }
    git_init(repo)
}

async fn daemon(dir: &tempfile::TempDir) -> TestDaemon {
    ensure_pdo_on_path();
    let path = dir.path().to_path_buf();
    TestDaemon::spawn(move |repo| seed(repo, &path))
        .await
        .unwrap()
}

async fn command(daemon: &TestDaemon, run_id: &str, command: Value) -> Value {
    let path = format!("/runs/{run_id}/commands");
    let (status, answer) = post_json(daemon, &path, command).await;
    assert_eq!(status, 200, "{answer}");
    answer
}

fn assert_closed(said: &str) {
    assert!(said.contains("loop 'lp' is closed"), "{said}");
    assert!(said.contains("'Review' (id rev)"), "{said}");
    assert!(!said.contains("max_iter"), "{said}");
}

#[tokio::test]
async fn a_closed_loop_is_left_by_the_route_its_messages_name() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = daemon(&dir).await;
    let run_id = create_run(&daemon, "refused").await;
    wait_node_status(&daemon, &run_id, "rev", "running").await;
    let close = json!({ "kind": "end_region", "region_id": "lp" });
    let closed = command(&daemon, &run_id, close).await;
    assert_eq!(closed["run_status"], "running", "{closed}");
    std::fs::write(dir.path().join("go"), "").unwrap();
    let run = wait_run_status(&daemon, &run_id, "awaiting_user").await;
    assert_closed(run["awaiting_reason"].as_str().unwrap());

    let bump = ["run", "region", &run_id, "lp", "--bump", "1"];
    let said = pdo(&daemon, &bump).await.ok().to_string();
    let still = "lp given 1 more lap(s): nothing started, run still awaiting_user: ";
    assert!(said.starts_with(still), "{said}");
    assert_closed(&said);
    let after = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(after["awaiting_reason"], run["awaiting_reason"]);

    let route = [
        "run",
        "force-route",
        &run_id,
        "--from",
        "rev",
        "--to",
        "end",
    ];
    let line = format!("{run_id} routed from rev to end");
    assert_eq!(
        pdo(&daemon, &route).await.ok(),
        format!("{line} (run completed)\n")
    );
    let again = pdo(&daemon, &[&route[..], &["--json"]].concat())
        .await
        .json();
    assert_eq!(
        again,
        json!({
            "ok": true, "run_status": "completed", "noop": true,
            "reason": "the run is already completed"
        })
    );
}

#[tokio::test]
async fn the_node_after_an_empty_collection_reads_that_the_list_was_empty() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = daemon(&dir).await;
    let run_id = create_run(&daemon, "nobody").await;
    wait_run_status(&daemon, &run_id, "completed").await;

    let events = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    let started = events.as_array().unwrap().iter();
    let sum = started
        .filter(|e| e["kind"] == "node_started")
        .find(|e| e["node_id"] == "sum");
    let prompt = sum.unwrap()["payload"].to_string();
    assert!(prompt.contains("`work`: the list was empty"), "{prompt}");
}
