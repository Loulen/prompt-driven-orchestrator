//! The branches a Run took, lap by lap, as `GET /runs/{id}/branches` says them,
//! once it completed and once it is archived.
//!
//! Real daemon, real `script` nodes.

use std::path::Path;

use serde_json::{json, Value};

use crate::common::flow::{
    create_run, git_init, post_json, wait_node_status, wait_run_status, write_pipeline,
};
use crate::common::{ensure_pdo_on_path, TestDaemon};

/// `review` refuses twice; `docs`, beside the loop, leads to `ship` too.
const LAPS: &str = r#"name: laps
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: code, name: code, type: script, outputs: [{ name: out }] }
  - { id: review, name: review, type: script, outputs: [{ name: out }] }
  - { id: docs, name: docs, type: script, outputs: [{ name: out }] }
  - { id: ship, name: ship, type: script, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: code, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: docs, port: task } }
  - { source: { node: code, port: out }, target: { node: review, port: code } }
  - { source: { node: review, port: out }, target: { node: code, port: review }, when: { verdict: { eq: FAIL } } }
  - { source: { node: review, port: out }, target: { node: ship, port: review }, when: { verdict: { eq: PASS } } }
  - { source: { node: docs, port: out }, target: { node: ship, port: docs } }
  - { source: { node: ship, port: out }, target: { node: end, port: result } }
loops:
  - { id: lp, kind: bounded, members: [code, review], max_iter: 5 }
"#;

const REVIEW_TO_SHIP: usize = 4;

/// `docs` is held as long as `hold` exists; `review` says PASS from lap `pass_at`.
fn seed(repo: &Path, hold: &Path, pass_at: i64) -> anyhow::Result<()> {
    let head = "#!/usr/bin/env bash\nset -euo pipefail\n";
    write_pipeline(repo, "laps", LAPS)?;
    let prompts = repo.join(".pdo/pipelines/laps.prompts");
    let says = |text: &str| format!("{head}printf -- '{text}' > \"$PDO_OUTPUT_OUT\"\n");
    let review = format!(
        "{head}v=FAIL; [ \"$PDO_NODE_ITER\" -ge {pass_at} ] && v=PASS\n\
         printf -- '---\\nverdict: %s\\n---\\n' \"$v\" > \"$PDO_OUTPUT_OUT\"\n"
    );
    let docs = format!(
        "{head}while [ -f '{}' ]; do sleep 0.1; done\n\
         echo docs > \"$PDO_OUTPUT_OUT\"\n",
        hold.display()
    );
    std::fs::write(prompts.join("code.md"), says("code\\n"))?;
    std::fs::write(prompts.join("review.md"), review)?;
    std::fs::write(prompts.join("docs.md"), docs)?;
    std::fs::write(prompts.join("ship.md"), says("shipped\\n"))?;
    git_init(repo)
}

async fn branches(daemon: &TestDaemon, run_id: &str) -> Value {
    let answer = reqwest::Client::new()
        .get(format!("{}/runs/{run_id}/branches", daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 200);
    answer.json().await.unwrap()
}

/// `[lap, outcome, forced, the verdict read]` of each lap of an edge.
fn laps(branches: &Value, edge: usize) -> Value {
    let laps = branches["edges"][edge]["laps"].as_array().unwrap().iter();
    laps.map(|lap| {
        json!([
            lap["lap"],
            lap["outcome"],
            lap["forced"],
            lap["read"][0]["value"]
        ])
    })
    .collect()
}

#[tokio::test]
async fn a_finished_run_says_the_branches_of_each_lap_and_an_archived_one_too() {
    ensure_pdo_on_path();
    let dir = tempfile::tempdir().unwrap();
    let hold = dir.path().join("hold");
    let daemon = TestDaemon::spawn(move |repo| seed(repo, &hold, 3))
        .await
        .unwrap();
    let run_id = create_run(&daemon, "laps").await;
    wait_run_status(&daemon, &run_id, "completed").await;

    let done = branches(&daemon, &run_id).await;
    let expected = json!([
        [3, "taken", false, "PASS"],
        [2, "not_taken", false, "FAIL"],
        [1, "not_taken", false, "FAIL"]
    ]);
    assert_eq!(laps(&done, REVIEW_TO_SHIP), expected, "{done:#}");
    assert_eq!(done["edges"][REVIEW_TO_SHIP]["waits_for"], json!([]));

    let path = format!("/runs/{run_id}/commands");
    let (status, answer) = post_json(
        &daemon,
        &path,
        json!({ "kind": "cleanup_run", "force": true }),
    )
    .await;
    assert!((200..300).contains(&status), "{answer}");
    daemon.teardowns_settled().await;
    assert_eq!(branches(&daemon, &run_id).await, done);
}

#[tokio::test]
async fn a_forced_route_is_said_with_the_branch_its_target_waits_for() {
    ensure_pdo_on_path();
    let dir = tempfile::tempdir().unwrap();
    let hold = dir.path().join("hold");
    std::fs::write(&hold, "").unwrap();
    let held = hold.clone();
    let daemon = TestDaemon::spawn(move |repo| seed(repo, &held, 9))
        .await
        .unwrap();
    let run_id = create_run(&daemon, "laps").await;
    let last_lap = |run: &Value| {
        let review = &run["nodes"]["review"];
        review["iter"] == 5 && review["status"] == "completed"
    };
    crate::common::flow::wait_run(&daemon, &run_id, "lap 5 is over", last_lap).await;
    wait_node_status(&daemon, &run_id, "docs", "running").await;

    let path = format!("/runs/{run_id}/commands");
    let route = json!({ "kind": "force_route", "from": "review", "target": "ship" });
    let (status, answer) = post_json(&daemon, &path, route).await;
    assert_eq!(status, 200, "{answer}");

    let forced = branches(&daemon, &run_id).await;
    let at_last = &laps(&forced, REVIEW_TO_SHIP)[0];
    assert_eq!(*at_last, json!([5, "taken", true, "FAIL"]), "{forced:#}");
    let waits_for = &forced["edges"][REVIEW_TO_SHIP]["waits_for"];
    assert_eq!(*waits_for, json!(["docs"]), "{forced:#}");
    std::fs::remove_file(&hold).unwrap();
    wait_run_status(&daemon, &run_id, "completed").await;
}

/// Save `yaml` as the pipeline of the Run, as « Edit for this run » does.
async fn save_for_this_run(daemon: &TestDaemon, run_id: &str, yaml: &str) {
    let answer = reqwest::Client::new()
        .put(format!("{}/runs/{run_id}/pipeline", daemon.url()))
        .json(&json!({ "yaml": yaml }))
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 200, "{}", answer.text().await.unwrap());
}

/// Once its laps are over, a Run gets another edge from `review` to `ship`, and the
/// condition of the first one is rewritten: neither can be said of those laps.
#[tokio::test]
async fn an_edge_edited_after_its_laps_can_no_longer_be_judged() {
    ensure_pdo_on_path();
    let dir = tempfile::tempdir().unwrap();
    let hold = dir.path().join("hold");
    std::fs::write(&hold, "").unwrap();
    let held = hold.clone();
    let daemon = TestDaemon::spawn(move |repo| seed(repo, &held, 9))
        .await
        .unwrap();
    let run_id = create_run(&daemon, "laps").await;
    let last_lap = |run: &Value| {
        let review = &run["nodes"]["review"];
        review["iter"] == 5 && review["status"] == "completed"
    };
    crate::common::flow::wait_run(&daemon, &run_id, "lap 5 is over", last_lap).await;
    wait_node_status(&daemon, &run_id, "docs", "running").await;
    let before = branches(&daemon, &run_id).await;
    assert_eq!(laps(&before, REVIEW_TO_SHIP)[0][1], "not_taken");

    let added = "  - { source: { node: review, port: out }, target: { node: ship, port: extra }, when: { verdict: { eq: FAIL } } }\nloops:";
    let edited = LAPS
        .replace("verdict: { eq: PASS }", "score: { gte: 4 }")
        .replace("loops:", added);
    save_for_this_run(&daemon, &run_id, &edited).await;

    let after = branches(&daemon, &run_id).await;
    for edge in [REVIEW_TO_SHIP, REVIEW_TO_SHIP + 3] {
        let laps = after["edges"][edge]["laps"].as_array().unwrap();
        assert_eq!(laps.len(), 5);
        for lap in laps {
            assert_eq!(lap["outcome"], "unknown", "{after:#}");
            assert_eq!(lap["reason"], "pipeline_changed", "{after:#}");
            assert_eq!(lap["read"], json!([]), "{after:#}");
        }
        assert_eq!(after["edges"][edge]["waits_for"], json!([]));
    }
    // The others are the ones the Run was launched with.
    for edge in [0, 1, 2, 3, 5, 6] {
        assert_eq!(after["edges"][edge], before["edges"][edge], "edge {edge}");
    }

    let path = format!("/runs/{run_id}/commands");
    let cleanup = json!({ "kind": "cleanup_run", "force": true });
    let (status, answer) = post_json(&daemon, &path, cleanup).await;
    assert!((200..300).contains(&status), "{answer}");
    daemon.teardowns_settled().await;
    std::fs::remove_file(&hold).unwrap();
    let archived = branches(&daemon, &run_id).await;
    for edge in 1..5 {
        assert_eq!(archived["edges"][edge], after["edges"][edge], "edge {edge}");
    }
}

#[tokio::test]
async fn an_unknown_run_has_no_branches() {
    let daemon = TestDaemon::spawn(git_init).await.unwrap();
    let answer = reqwest::get(format!("{}/runs/nope/branches", daemon.url())).await;
    assert_eq!(answer.unwrap().status(), 404);
}
