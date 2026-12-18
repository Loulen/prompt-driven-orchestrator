//! The durable store of the Runs archived (ADR-0020) is under the daemon's
//! home root, never the process `$HOME`: a test daemon, given its own home,
//! keeps an archived Run there, and forgetting the Run removes it from there.
//! Nothing of it lands in the real `~/.pdo/runs`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::flow::git_init;
use crate::common::{ensure_pdo_on_path, TestDaemon};

const PIPELINE: &str = "durable-home";

const PIPELINE_YAML: &str = r#"name: durable-home
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: note
    name: note
    type: script
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: note, port: in }
  - source: { node: note, port: out }
    target: { node: end, port: result }
"#;

const SCRIPT: &str = "#!/usr/bin/env bash\nset -euo pipefail\n\
    printf 'noted\\n' > \"$PDO_OUTPUT_OUT\"\n";

fn seed(repo: &Path) -> anyhow::Result<()> {
    let dir = repo.join(".pdo").join("pipelines");
    std::fs::create_dir_all(dir.join(format!("{PIPELINE}.prompts")))?;
    std::fs::write(dir.join(format!("{PIPELINE}.yaml")), PIPELINE_YAML)?;
    std::fs::write(dir.join(format!("{PIPELINE}.prompts/note.md")), SCRIPT)?;
    git_init(repo)
}

async fn send(daemon: &TestDaemon, method: reqwest::Method, path: &str, body: Value) -> u16 {
    reqwest::Client::new()
        .request(method, format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap()
        .status()
        .as_u16()
}

/// A Run of `daemon`, completed then archived.
async fn archived_run(daemon: &TestDaemon) -> String {
    let created = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .json(&json!({
            "pipeline": PIPELINE,
            "input": "go",
            "target_repo": daemon.target_repo(),
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status().as_u16(), 201);
    let created: Value = created.json().await.unwrap();
    let run_id = created["run_id"].as_str().unwrap().to_string();

    let started = std::time::Instant::now();
    loop {
        let run = daemon.get_json(&format!("/runs/{run_id}")).await;
        if run["status"] == "completed" {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(30), "{run}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let status = send(
        daemon,
        reqwest::Method::POST,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "cleanup_run", "force": true }),
    )
    .await;
    assert!((200..300).contains(&status), "cleanup_run: {status}");
    daemon.teardowns_settled().await;
    run_id
}

fn in_process_home(run_id: &str) -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".pdo/runs").join(run_id))
}

#[tokio::test]
async fn an_archived_run_is_kept_under_the_daemons_home_not_the_process_home() {
    ensure_pdo_on_path();
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = archived_run(&daemon).await;

    let durable = daemon.durable_run_dir(&run_id);
    assert_eq!(
        durable,
        daemon.repo_root().join("home/.pdo/runs").join(&run_id)
    );
    assert!(durable.join("pipeline.yaml").is_file(), "{durable:?}");
    assert!(
        durable
            .join("artifacts/note/iter-1/out/output.md")
            .is_file(),
        "{durable:?}"
    );
    if let Some(leaked) = in_process_home(&run_id) {
        assert!(!leaked.exists(), "the Run leaked into {leaked:?}");
    }
}

#[tokio::test]
async fn forgetting_an_archived_run_removes_it_from_the_daemons_home() {
    ensure_pdo_on_path();
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = archived_run(&daemon).await;
    let durable = daemon.durable_run_dir(&run_id);
    assert!(durable.is_dir());

    let status = send(
        &daemon,
        reqwest::Method::DELETE,
        &format!("/runs/{run_id}"),
        Value::Null,
    )
    .await;
    assert!((200..300).contains(&status), "forget: {status}");
    assert!(!durable.exists(), "{durable:?} stays");
}
