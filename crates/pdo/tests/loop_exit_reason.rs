//! CORE-665 — a bounded loop that is out of laps, or closed by `end_region`, and
//! leaves through an edge into `End` with a `reason:` ends its Run `halted` on
//! that reason. The back-edge is listed first: that order used to complete the
//! Run and lose the reason.

use crate::common::flow::{create_run, node_is_live, post_json, wait_run, write_pipeline};
use crate::common::TestDaemon;

/// `build -> check` in a loop; `check -> end` on a FAIL from lap `from_lap` on.
fn yaml(name: &str, max_iter: i64, from_lap: i64) -> String {
    format!(
        r#"name: {name}
version: "1.0"
nodes:
  - {{ id: start, name: Start, type: start, outputs: [{{ name: user_prompt }}] }}
  - {{ id: build, name: Build, type: agent, isolated_worktree: false, inputs: [{{ name: in }}], outputs: [{{ name: out }}] }}
  - {{ id: check, name: Check, type: agent, isolated_worktree: false, inputs: [{{ name: in }}], outputs: [{{ name: out }}] }}
  - {{ id: end, name: End, type: end, inputs: [{{ name: result }}] }}
edges:
  - source: {{ node: start, port: user_prompt }}
    target: {{ node: build, port: in }}
  - source: {{ node: build, port: out }}
    target: {{ node: check, port: in }}
  - source: {{ node: check, port: out }}
    target: {{ node: build, port: in }}
    when: {{ verdict: {{ eq: FAIL }} }}
  - source: {{ node: check, port: out }}
    target: {{ node: end, port: result }}
    when: {{ verdict: {{ eq: FAIL }}, iter: {{ gte: {from_lap} }} }}
    reason: "gave up after {{iter}} laps, {{node-id}} said {{verdict}}"
loops:
  - {{ id: work_loop, kind: bounded, members: [build, check], max_iter: {max_iter} }}
"#
    )
}

fn seed(repo: &std::path::Path) -> anyhow::Result<()> {
    for (name, max_iter, from_lap) in [("out-of-laps", 2, 2), ("closed-by-hand", 3, 1)] {
        write_pipeline(repo, name, &yaml(name, max_iter, from_lap))?;
        let prompts = repo.join(".pdo/pipelines").join(format!("{name}.prompts"));
        for id in ["build", "check"] {
            std::fs::write(prompts.join(format!("{id}.md")), "You are a test node.\n")?;
        }
    }
    crate::common::flow::git_init(repo)
}

/// Waits until `node_id` runs `iter`, its session up.
async fn wait_for_lap(daemon: &TestDaemon, run_id: &str, node_id: &str, iter: i64) {
    wait_run(
        daemon,
        run_id,
        &format!("{node_id} runs lap {iter}"),
        |run| {
            run["nodes"][node_id]["iter"].as_i64() == Some(iter)
                && run["nodes"][node_id]["status"] == "running"
        },
    )
    .await;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !node_is_live(daemon, run_id, node_id).await {
        assert!(
            std::time::Instant::now() < deadline,
            "{node_id} lap {iter} never went live"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// Completes `node_id` on `iter`, `verdict` in its output, as `pdo complete` does.
async fn complete_lap(daemon: &TestDaemon, run_id: &str, node_id: &str, iter: i64, verdict: &str) {
    wait_for_lap(daemon, run_id, node_id, iter).await;
    let dir = crate::common::flow::worktree(daemon, run_id)
        .join(format!(".pdo/artifacts/{node_id}/iter-{iter}/out"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("output.md"),
        format!("---\nverdict: {verdict}\n---\nout\n"),
    )
    .unwrap();
    let (status, body) = post_json(
        daemon,
        &format!("/runs/{run_id}/nodes/{node_id}/done"),
        serde_json::json!({ "iter": iter }),
    )
    .await;
    assert_eq!(status, 200, "{node_id} completes lap {iter}: {body}");
}

/// The Run ends `halted` on `message`, and its log ends it that way only.
async fn assert_halted_on(daemon: &TestDaemon, run_id: &str, message: &str) {
    let run = wait_run(daemon, run_id, "the run is over", |run| {
        run["status"] == "halted" || run["status"] == "completed"
    })
    .await;
    assert_eq!(run["status"], "halted", "{run}");
    assert_eq!(run["failure_reason"], message, "{run}");

    let log = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    let ends: Vec<(&str, &serde_json::Value)> = log
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| match e["kind"].as_str() {
            Some(kind @ ("run_halted" | "run_completed")) => Some((kind, &e["payload"]["message"])),
            _ => None,
        })
        .collect();
    assert_eq!(
        ends,
        vec![("run_halted", &serde_json::json!(message))],
        "{log:#}"
    );
}

#[tokio::test]
async fn a_loop_out_of_laps_halts_its_run_on_the_reason_of_its_exit() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, "out-of-laps").await;

    for lap in [1, 2] {
        complete_lap(&daemon, &run_id, "build", lap, "none").await;
        complete_lap(&daemon, &run_id, "check", lap, "FAIL").await;
    }

    assert_halted_on(&daemon, &run_id, "gave up after 2 laps, check said FAIL").await;
}

#[tokio::test]
async fn a_loop_closed_by_hand_halts_its_run_on_the_reason_of_its_exit() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, "closed-by-hand").await;

    complete_lap(&daemon, &run_id, "build", 1, "none").await;
    wait_for_lap(&daemon, &run_id, "check", 1).await;
    let (status, body) = post_json(
        &daemon,
        &format!("/runs/{run_id}/commands"),
        serde_json::json!({ "kind": "end_region", "region_id": "work_loop" }),
    )
    .await;
    assert_eq!(status, 200, "end_region: {body}");
    complete_lap(&daemon, &run_id, "check", 1, "FAIL").await;

    assert_halted_on(&daemon, &run_id, "gave up after 1 laps, check said FAIL").await;
}
