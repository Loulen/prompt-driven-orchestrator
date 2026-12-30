//! Layer 3a — « Attente des nœuds lancés » (ADR-0086) over a real daemon: a
//! Run that reaches `End` while a node it launched still runs stays
//! `running`, says how many nodes it waits for, then ends when the node is
//! done — and the list of Runs follows. How it reached `End` is kept meanwhile:
//! a forced route, the exit of a loop (CORE-669).

use crate::common::TestDaemon;
use crate::declared_wait::{get_json, wait_node_status};

const PIPELINE: &str = "waiting";

/// `start → worker → end`, plus the on-demand `review` fed by `worker`.
const YAML: &str = r#"name: waiting
version: "1.0"
wait_for_started_nodes: true
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: worker
    name: worker
    type: agent
    isolated_worktree: false
    inputs:
      - name: task
    outputs:
      - name: result
    view: { x: 200, y: 100 }
  - id: review
    name: review
    type: agent
    isolated_worktree: false
    on_demand: true
    outputs:
      - name: result
    view: { x: 200, y: 300 }
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: worker, port: task }
  - source: { node: worker, port: result }
    target: { node: review, port: work }
  - source: { node: worker, port: result }
    target: { node: end, port: result }
"#;

/// `a -> b` on a PASS, `b -> end`, beside `slow`, which leads nowhere.
const FORCED_YAML: &str = r#"name: waiting
version: "1.0"
wait_for_started_nodes: true
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: a, name: a, type: agent, isolated_worktree: false, outputs: [{ name: result }] }
  - { id: slow, name: slow, type: agent, isolated_worktree: false, outputs: [{ name: result }] }
  - { id: b, name: b, type: agent, isolated_worktree: false, outputs: [{ name: result }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: a, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: slow, port: task } }
  - { source: { node: a, port: result }, target: { node: b, port: in }, when: { verdict: { eq: pass } } }
  - { source: { node: b, port: result }, target: { node: end, port: result } }
"#;

/// A loop of 2 laps that `check` closes, left by `build -> end` with a reason,
/// beside `slow -> end`.
const LOOP_YAML: &str = r#"name: waiting
version: "1.0"
wait_for_started_nodes: true
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: build, name: build, type: agent, isolated_worktree: false, outputs: [{ name: result }] }
  - { id: check, name: check, type: agent, isolated_worktree: false, outputs: [{ name: result }] }
  - { id: slow, name: slow, type: agent, isolated_worktree: false, outputs: [{ name: result }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: build, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: slow, port: task } }
  - { source: { node: build, port: result }, target: { node: check, port: code } }
  - { source: { node: check, port: result }, target: { node: build, port: review }, when: { verdict: { eq: FAIL } } }
  - { source: { node: build, port: result }, target: { node: end, port: result }, when: { verdict: { eq: FAIL }, iter: { gte: 2 } }, reason: "{node-id} gave up at lap {iter}: {verdict}" }
  - { source: { node: slow, port: result }, target: { node: end, port: result } }
loops:
  - { id: work_loop, kind: bounded, members: [build, check], max_iter: 2 }
"#;

fn seed(repo: &std::path::Path) -> anyhow::Result<()> {
    seed_with(repo, YAML, &["worker", "review"])
}

fn seed_with(repo: &std::path::Path, yaml: &str, nodes: &[&str]) -> anyhow::Result<()> {
    let pipelines_dir = repo.join(".pdo").join("pipelines");
    std::fs::create_dir_all(&pipelines_dir)?;
    std::fs::write(pipelines_dir.join(format!("{PIPELINE}.yaml")), yaml)?;
    let prompts = pipelines_dir.join(format!("{PIPELINE}.prompts"));
    std::fs::create_dir_all(&prompts)?;
    for node in nodes {
        std::fs::write(prompts.join(format!("{node}.md")), "You work.\n")?;
    }
    let git = |args: &[&str]| -> anyhow::Result<()> {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(repo)
            .output()?;
        anyhow::ensure!(out.status.success(), "git {args:?} failed");
        Ok(())
    };
    git(&["init", "-q", "-b", "main"])?;
    git(&["config", "user.email", "test@example.com"])?;
    git(&["config", "user.name", "Test"])?;
    git(&["config", "commit.gpgsign", "false"])?;
    std::fs::write(repo.join(".gitignore"), ".pdo/runs/\n")?;
    git(&["add", "."])?;
    git(&["commit", "-q", "-m", "init"])?;
    Ok(())
}

async fn post(daemon: &TestDaemon, path: &str, body: serde_json::Value) -> (u16, String) {
    let resp = reqwest::Client::new()
        .post(format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    (
        resp.status().as_u16(),
        resp.text().await.unwrap_or_default(),
    )
}

async fn complete(daemon: &TestDaemon, run_id: &str, node_id: &str) {
    complete_lap(daemon, run_id, node_id, 1, "done\n").await;
}

async fn complete_lap(daemon: &TestDaemon, run_id: &str, node_id: &str, iter: i64, output: &str) {
    let dir = daemon
        .repo_root()
        .join(".pdo/runs")
        .join(run_id)
        .join("worktree/.pdo/artifacts")
        .join(node_id)
        .join(format!("iter-{iter}/result"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("output.md"), output).unwrap();
    let (status, body) = post(
        daemon,
        &format!("/runs/{run_id}/nodes/{node_id}/done"),
        serde_json::json!({ "iter": iter }),
    )
    .await;
    assert_eq!(status, 200, "completion of {node_id}: {body}");
}

async fn list_entry(daemon: &TestDaemon, run_id: &str) -> serde_json::Value {
    let list = get_json(daemon, "/runs").await;
    list.as_array()
        .unwrap()
        .iter()
        .find(|r| r["run_id"] == run_id)
        .cloned()
        .unwrap_or_else(|| panic!("run {run_id} missing from GET /runs: {list}"))
}

async fn wait_run_status(daemon: &TestDaemon, run_id: &str, want: &str) -> serde_json::Value {
    for _ in 0..600 {
        let run = get_json(daemon, &format!("/runs/{run_id}")).await;
        if run["status"] == want {
            return run;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("run {run_id} never reached `{want}`");
}

async fn launch(daemon: &TestDaemon) -> String {
    let (status, body) = post(
        daemon,
        "/runs",
        serde_json::json!({
            "pipeline": PIPELINE,
            "input": "work",
            "name": "waiting-run",
            "target_repo": daemon.target_repo(),
        }),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    serde_json::from_str::<serde_json::Value>(&body).unwrap()["run_id"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn a_run_stays_running_at_end_while_a_started_node_runs_then_ends() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = launch(&daemon).await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;

    // The runtime left the on-demand node alone; the user launches it.
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert!(run["nodes"]["review"].is_null(), "{run}");
    let (status, body) = post(
        &daemon,
        &format!("/runs/{run_id}/nodes/review/start"),
        serde_json::json!({}),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    wait_node_status(&daemon, &run_id, "review", "running").await;

    // `End` is reached, but `review` still runs: the Run waits for it.
    complete(&daemon, &run_id, "worker").await;
    wait_node_status(&daemon, &run_id, "worker", "completed").await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "running", "{run}");
    assert_eq!(run["waiting_for_started_nodes"], 1, "{run}");
    let entry = list_entry(&daemon, &run_id).await;
    assert_eq!(entry["status"], "running", "{entry}");
    assert_eq!(entry["waiting_for_started_nodes"], 1, "{entry}");

    // The last started node completes: the Run ends, and the list follows.
    complete(&daemon, &run_id, "review").await;
    let run = wait_run_status(&daemon, &run_id, "completed").await;
    assert!(run["waiting_for_started_nodes"].is_null(), "{run}");
    let entry = list_entry(&daemon, &run_id).await;
    assert_eq!(entry["status"], "completed", "{entry}");
    assert!(entry.get("waiting_for_started_nodes").is_none(), "{entry}");
}

/// Wait for lap `iter` of `node_id` to be at work.
async fn wait_lap(daemon: &TestDaemon, run_id: &str, node_id: &str, iter: i64) {
    for _ in 0..600 {
        let run = get_json(daemon, &format!("/runs/{run_id}")).await;
        let node = &run["nodes"][node_id];
        if node["iter"] == iter && node["status"] == "running" {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("lap {iter} of {node_id} never ran in {run_id}");
}

#[tokio::test]
async fn a_route_forced_to_end_completes_the_run_once_the_other_node_is_done() {
    let daemon = TestDaemon::spawn(|repo| seed_with(repo, FORCED_YAML, &["a", "slow", "b"]))
        .await
        .unwrap();
    let run_id = launch(&daemon).await;
    wait_node_status(&daemon, &run_id, "a", "running").await;
    wait_node_status(&daemon, &run_id, "slow", "running").await;
    complete_lap(&daemon, &run_id, "a", 1, "---\nverdict: fail\n---\n").await;
    wait_run_status(&daemon, &run_id, "awaiting_user").await;

    let (status, body) = post(
        &daemon,
        &format!("/runs/{run_id}/commands"),
        serde_json::json!({ "kind": "force_route", "from": "a", "target": "end" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    wait_run_status(&daemon, &run_id, "running").await;

    complete(&daemon, &run_id, "slow").await;
    wait_run_status(&daemon, &run_id, "completed").await;
}

#[tokio::test]
async fn a_loop_that_gave_up_halts_the_run_once_the_other_node_is_done() {
    let daemon = TestDaemon::spawn(|repo| seed_with(repo, LOOP_YAML, &["build", "check", "slow"]))
        .await
        .unwrap();
    let run_id = launch(&daemon).await;
    wait_node_status(&daemon, &run_id, "slow", "running").await;
    for lap in [1, 2] {
        wait_lap(&daemon, &run_id, "build", lap).await;
        complete_lap(&daemon, &run_id, "build", lap, "done\n").await;
        wait_lap(&daemon, &run_id, "check", lap).await;
        complete_lap(&daemon, &run_id, "check", lap, "---\nverdict: FAIL\n---\n").await;
    }
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "running", "{run}");

    complete(&daemon, &run_id, "slow").await;
    let run = wait_run_status(&daemon, &run_id, "halted").await;
    assert_eq!(run["failure_reason"], "build gave up at lap 2: FAIL");
}
