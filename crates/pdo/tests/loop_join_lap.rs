//! CORE-688: from lap 2 on, a node that waits for several nodes of its loop
//! waits for all of them, and reads what they wrote at this lap.

use crate::common::flow::{create_run, wait_run_status, worktree, write_pipeline};
use crate::common::TestDaemon;
use crate::loop_member_first_lap::{complete_lap, wait_for_lap};

/// `b` runs between `a` and the join `c`, which `a` feeds too.
const TRIANGLE: &str = r#"name: join-lap
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: a, name: A, type: agent, isolated_worktree: false, inputs: [{ name: in }], outputs: [{ name: out }] }
  - { id: b, name: B, type: agent, isolated_worktree: false, inputs: [{ name: in }], outputs: [{ name: out }] }
  - { id: c, name: C, type: agent, isolated_worktree: false, inputs: [{ name: plan }, { name: work }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: a, port: in } }
  - { source: { node: a, port: out }, target: { node: b, port: in } }
  - { source: { node: a, port: out }, target: { node: c, port: plan } }
  - { source: { node: b, port: out }, target: { node: c, port: work } }
  - { source: { node: c, port: out }, target: { node: a, port: in }, when: { verdict: { eq: FAIL } } }
  - { source: { node: c, port: out }, target: { node: end, port: result }, when: { verdict: { eq: PASS } } }
loops:
  - { id: r, kind: bounded, members: [a, b, c], max_iter: 3 }
"#;

/// `ship`, after the loop, is fed by the gate `c` on PASS and by `b`, behind `s`.
const SHIP_AFTER_THE_LOOP: &str = r#"name: join-lap
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: a, name: A, type: agent, isolated_worktree: false, inputs: [{ name: in }], outputs: [{ name: out }] }
  - { id: s, name: S, type: agent, isolated_worktree: false, inputs: [{ name: in }], outputs: [{ name: out }] }
  - { id: b, name: B, type: agent, isolated_worktree: false, inputs: [{ name: in }], outputs: [{ name: out }] }
  - { id: c, name: C, type: agent, isolated_worktree: false, inputs: [{ name: in }], outputs: [{ name: out }] }
  - { id: ship, name: Ship, type: agent, isolated_worktree: false, inputs: [{ name: go }, { name: work }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: a, port: in } }
  - { source: { node: a, port: out }, target: { node: c, port: in } }
  - { source: { node: a, port: out }, target: { node: s, port: in } }
  - { source: { node: s, port: out }, target: { node: b, port: in } }
  - { source: { node: b, port: out }, target: { node: ship, port: work } }
  - { source: { node: b, port: out }, target: { node: a, port: in }, when: { verdict: { eq: AGAIN } } }
  - { source: { node: c, port: out }, target: { node: ship, port: go }, when: { verdict: { eq: PASS } } }
  - { source: { node: c, port: out }, target: { node: a, port: in }, when: { verdict: { eq: FAIL } } }
  - { source: { node: ship, port: out }, target: { node: end, port: result } }
loops:
  - { id: r, kind: bounded, members: [a, s, b, c], max_iter: 3 }
"#;

const PIPELINE: &str = "join-lap";

async fn launched(yaml: &'static str, nodes: &'static [&'static str]) -> (TestDaemon, String) {
    let daemon = TestDaemon::spawn(move |repo: &std::path::Path| {
        write_pipeline(repo, PIPELINE, yaml)?;
        let prompts = repo
            .join(".pdo/pipelines")
            .join(format!("{PIPELINE}.prompts"));
        for id in nodes {
            std::fs::write(prompts.join(format!("{id}.md")), "You are a test node.\n")?;
        }
        crate::common::flow::git_init(repo)
    })
    .await
    .unwrap();
    let run_id = create_run(&daemon, PIPELINE).await;
    (daemon, run_id)
}

/// Every launch of the Run, sorted: `b2`, `b` at lap 2.
async fn starts(daemon: &TestDaemon, run_id: &str) -> Vec<String> {
    let events = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    let mut starts: Vec<String> = events
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "node_started")
        .map(|e| format!("{}{}", e["node_id"].as_str().unwrap(), e["iter"]))
        .collect();
    starts.sort();
    starts
}

/// What `node` was told to read at `lap`.
fn preamble(daemon: &TestDaemon, run_id: &str, node: &str, lap: i64) -> String {
    let prompt = format!(".pdo/prompts/{node}-iter-{lap}.md");
    std::fs::read_to_string(worktree(daemon, run_id).join(prompt)).unwrap()
}

#[tokio::test]
async fn at_lap_2_a_join_waits_for_its_slow_feeder_and_reads_the_work_of_the_lap() {
    let (daemon, run_id) = launched(TRIANGLE, &["a", "b", "c"]).await;
    complete_lap(&daemon, &run_id, "a", 1, "note: x").await;
    complete_lap(&daemon, &run_id, "b", 1, "note: x").await;
    complete_lap(&daemon, &run_id, "c", 1, "verdict: FAIL").await;

    complete_lap(&daemon, &run_id, "a", 2, "note: x").await;
    wait_for_lap(&daemon, &run_id, "b", 2).await;
    assert_eq!(
        starts(&daemon, &run_id).await,
        ["a1", "a2", "b1", "b2", "c1"],
        "c waits for b at lap 2"
    );
    complete_lap(&daemon, &run_id, "b", 2, "note: x").await;
    wait_for_lap(&daemon, &run_id, "c", 2).await;
    let read = preamble(&daemon, &run_id, "c", 2);
    for producer in ["a", "b"] {
        let work = format!("{producer}/iter-2/out/output.md");
        assert!(read.contains(&work), "c reads {work}: {read}");
    }
    complete_lap(&daemon, &run_id, "c", 2, "verdict: PASS").await;

    wait_run_status(&daemon, &run_id, "completed").await;
    assert_eq!(
        starts(&daemon, &run_id).await,
        ["a1", "a2", "b1", "b2", "c1", "c2"]
    );
}

#[tokio::test]
async fn a_node_after_the_loop_reads_its_feeder_s_work_of_the_last_lap() {
    let (daemon, run_id) = launched(SHIP_AFTER_THE_LOOP, &["a", "s", "b", "c", "ship"]).await;
    complete_lap(&daemon, &run_id, "a", 1, "note: x").await;
    complete_lap(&daemon, &run_id, "s", 1, "note: x").await;
    complete_lap(&daemon, &run_id, "b", 1, "note: x").await;
    complete_lap(&daemon, &run_id, "c", 1, "verdict: FAIL").await;

    complete_lap(&daemon, &run_id, "a", 2, "note: x").await;
    complete_lap(&daemon, &run_id, "c", 2, "verdict: PASS").await;
    complete_lap(&daemon, &run_id, "s", 2, "note: x").await;
    complete_lap(&daemon, &run_id, "b", 2, "note: x").await;
    complete_lap(&daemon, &run_id, "ship", 1, "note: x").await;

    let read = preamble(&daemon, &run_id, "ship", 1);
    assert!(read.contains("b/iter-2/out/output.md"), "{read}");
    assert!(!read.contains("b/iter-1/out/output.md"), "{read}");
    wait_run_status(&daemon, &run_id, "completed").await;
}
