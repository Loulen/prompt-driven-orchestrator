//! A node `waiting` for a session slot refuses an agent's completion
//! (CORE-527): a Restart throttled at the cap leaves its iteration row
//! `running`, and the late `pdo complete` of the session it replaced used to be
//! accepted. Refused now, by name; marking the node done (a person, the
//! Pipeline Manager) is still accepted.

use std::time::Duration;

use serde_json::{json, Value};

use crate::common::TestDaemon;

const PIPELINE_NAME: &str = "waiting-completion";
const PIPELINE_YAML: &str = r#"name: waiting-completion
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: solo
    name: solo
    type: agent
    isolated_worktree: false
    inputs:
      - name: in
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: solo, port: in }
"#;

fn seed(repo: &std::path::Path) -> anyhow::Result<()> {
    seed_with(repo, PIPELINE_YAML)
}

/// The same pipeline, its node isolated in a sub-worktree of its own and leading
/// to `End`.
fn seed_isolated(repo: &std::path::Path) -> anyhow::Result<()> {
    let isolated = PIPELINE_YAML.replace(
        "isolated_worktree: false",
        "isolated_worktree: true\n    outputs:\n      - name: out",
    );
    let into_end =
        "  - source: { node: solo, port: out }\n    target: { node: end, port: result }\n";
    seed_with(repo, &(isolated + into_end))
}

fn seed_with(repo: &std::path::Path, yaml: &str) -> anyhow::Result<()> {
    let pipelines = repo.join(".pdo").join("pipelines");
    std::fs::create_dir_all(&pipelines)?;
    std::fs::write(pipelines.join(format!("{PIPELINE_NAME}.yaml")), yaml)?;
    crate::common::flow::git_init(repo)?;
    Ok(())
}

async fn create_run(daemon: &TestDaemon) -> String {
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .json(&json!({
            "pipeline": PIPELINE_NAME,
            "input": "do it",
            "target_repo": daemon.target_repo(),
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);
    let body: Value = resp.json().await.unwrap();
    body["run_id"].as_str().unwrap().to_string()
}

async fn set_cap(daemon: &TestDaemon, cap: u32) {
    let resp = reqwest::Client::new()
        .put(format!("{}/settings", daemon.url()))
        .json(&json!({ "session_cap": cap }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "PUT /settings session_cap={cap}");
}

async fn post(daemon: &TestDaemon, path: &str, body: Value) -> (u16, Value) {
    let resp = reqwest::Client::new()
        .post(format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

async fn wait_status(daemon: &TestDaemon, run_id: &str, want: &str) -> Value {
    for _ in 0..150 {
        let run = daemon.get_json(&format!("/runs/{run_id}")).await;
        let live =
            want != "running" || crate::common::flow::node_is_live(daemon, run_id, "solo").await;
        if run["nodes"]["solo"]["status"] == want && live {
            return run;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("solo of {run_id} never became {want}");
}

/// `pdo <command> --reason late` as the node's session would run it: its exit
/// code and stderr.
async fn pdo_cli(daemon: &TestDaemon, run_id: &str, command: &str) -> (Option<i32>, String) {
    let (url, run_id, command) = (daemon.url(), run_id.to_string(), command.to_string());
    let out = tokio::task::spawn_blocking(move || {
        std::process::Command::new(env!("CARGO_BIN_EXE_pdo"))
            .args([command.as_str(), "--reason", "late"])
            .env("PDO_RUN_ID", &run_id)
            .env("PDO_NODE_ID", "solo")
            .env("PDO_NODE_ITER", "1")
            .env("PDO_DAEMON_URL", &url)
            .env_remove("PDO_SESSION_ID")
            .output()
            .expect("spawn pdo")
    })
    .await
    .unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn kill_session(daemon: &TestDaemon, run_id: &str) {
    let _ = std::process::Command::new("tmux")
        .args([
            "-L",
            &daemon.tmux_socket(),
            "kill-session",
            "-t",
            &format!("pdo-{run_id}-solo-iter-1"),
        ])
        .output();
}

#[tokio::test]
async fn a_throttled_restart_refuses_the_old_sessions_completion_and_accepts_mark_done() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    set_cap(&daemon, 2).await;
    let other = create_run(&daemon).await;
    wait_status(&daemon, &other, "running").await;
    let run_id = create_run(&daemon).await;
    wait_status(&daemon, &run_id, "running").await;

    // The cap drops under the live sessions: the Restart is throttled, and
    // the iteration row it leaves reads `running` under a `waiting` node.
    set_cap(&daemon, 1).await;
    let (status, body) = post(
        &daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "restart_node", "node_id": "solo", "iter": 1 }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["waiting"], true, "{body}");
    let run = wait_status(&daemon, &run_id, "waiting").await;
    let row = &run["nodes"]["solo"]["iterations"][0];
    assert_eq!(row["status"], "running", "{run:#}");

    // The old session's `pdo complete`: refused, by name, not recoverable.
    let (status, body) = post(
        &daemon,
        &format!("/runs/{run_id}/nodes/solo/done"),
        json!({ "iter": 1 }),
    )
    .await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "node_waiting", "{body}");
    assert_eq!(body["recoverable"], false, "{body}");
    assert!(
        body["message"]
            .as_str()
            .is_some_and(|m| m.contains("waiting for a session slot")),
        "{body}"
    );
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(
        run["nodes"]["solo"]["status"], "waiting",
        "nothing recorded"
    );

    // Its `pdo fail`: refused too, nothing recorded.
    let (status, body) = post(
        &daemon,
        &format!("/runs/{run_id}/nodes/solo/fail"),
        json!({ "iter": 1, "reason": "late" }),
    )
    .await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "node_waiting", "{body}");
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(
        run["nodes"]["solo"]["status"], "waiting",
        "nothing recorded"
    );

    // Marked done by a person: accepted.
    let (status, body) = post(
        &daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "mark_node_done", "node_id": "solo", "iter": 1 }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let run = wait_status(&daemon, &run_id, "completed").await;
    assert_eq!(run["nodes"]["solo"]["iterations"][0]["status"], "completed");

    kill_session(&daemon, &other);
    kill_session(&daemon, &run_id);
}

/// Isolated, so a delivery would look for a sub-worktree the throttled spawn
/// never cut: a node that never started has nothing to deliver.
#[tokio::test]
async fn a_node_waiting_before_its_first_start_is_marked_done() {
    let daemon = TestDaemon::spawn(seed_isolated).await.unwrap();
    set_cap(&daemon, 1).await;
    let first = create_run(&daemon).await;
    wait_status(&daemon, &first, "running").await;
    let run_id = create_run(&daemon).await;
    wait_status(&daemon, &run_id, "waiting").await;

    let (status, body) = post(
        &daemon,
        &format!("/runs/{run_id}/nodes/solo/done"),
        json!({ "iter": 1 }),
    )
    .await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "node_waiting", "{body}");

    // `pdo fail` and `pdo skip` from the CLI: refused with the `4` of « the
    // runtime has ruled, do not `pdo fail` », never the `1` of a breakdown.
    for command in ["fail", "skip"] {
        let (code, stderr) = pdo_cli(&daemon, &run_id, command).await;
        assert_eq!(code, Some(4), "pdo {command}: {stderr}");
        assert!(
            stderr.contains(&format!("pdo {command} REFUSED (node_waiting)")),
            "pdo {command}: {stderr}"
        );
        assert!(stderr.contains("Do NOT run `pdo fail`"), "{stderr}");
    }
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(
        run["nodes"]["solo"]["status"], "waiting",
        "nothing recorded"
    );

    // Its output written by hand, as whoever marks it done does.
    let worktree = daemon
        .repo_root()
        .join(format!(".pdo/runs/{run_id}/worktree"));
    let out = worktree.join(".pdo/artifacts/solo/iter-1/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("output.md"), "done by hand").unwrap();
    let (status, body) = post(
        &daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "mark_node_done", "node_id": "solo", "iter": 1 }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let run = wait_status(&daemon, &run_id, "completed").await;
    assert_eq!(run["nodes"]["solo"]["iterations"][0]["status"], "completed");
    crate::common::flow::wait_run_status(&daemon, &run_id, "completed").await;

    kill_session(&daemon, &first);
}
