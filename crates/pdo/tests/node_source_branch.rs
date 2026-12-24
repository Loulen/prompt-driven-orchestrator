//! A node knows the branch its Run started from (CORE-616), on a real daemon:
//! a script node and an agent node receive `PDO_SOURCE_BRANCH` (the branch the
//! launch named, else the default the Run retained) and
//! `PDO_SECONDARY_BASE_BRANCHES` (`alias=branch` per secondary repository), and
//! the agent's preamble names the source branch.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::flow::{git_init, seed_solo, wait_run, write_pipeline};
use crate::common::{ensure_pdo_on_path, TestDaemon};

/// `start -> worker (script) -> end`; the script writes what it reads to `out`.
const SCRIPT_PIPELINE: &str = r#"name: branches
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: worker
    name: Worker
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
    target: { node: worker, port: in }
  - source: { node: worker, port: out }
    target: { node: end, port: result }
"#;

const SCRIPT_BODY: &str = "#!/usr/bin/env bash\nset -euo pipefail\n\
    printf 'source=%s\\nsecondaries=%s\\n' \"${PDO_SOURCE_BRANCH:-unset}\" \
    \"${PDO_SECONDARY_BASE_BRANCHES:-unset}\" > \"$PDO_OUTPUT_OUT\"\n";

fn git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The daemon's repository: the script pipeline, the solo agent pipeline, and
/// a branch `integration/x` beside `main`.
fn seed(repo: &Path) -> anyhow::Result<()> {
    write_pipeline(repo, "branches", SCRIPT_PIPELINE)?;
    std::fs::write(
        repo.join(".pdo/pipelines/branches.prompts/worker.md"),
        SCRIPT_BODY,
    )?;
    seed_solo(repo, &[("solo", false)])?;
    git(repo, &["branch", "integration/x"]);
    Ok(())
}

async fn launch(daemon: &TestDaemon, pipeline: &str, extra: Value) -> String {
    let mut body = json!({
        "pipeline": pipeline,
        "input": "go",
        "target_repo": daemon.target_repo(),
    });
    for (key, value) in extra.as_object().unwrap() {
        body[key] = value.clone();
    }
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    assert_eq!(status, 201, "POST /runs: {text}");
    serde_json::from_str::<Value>(&text).unwrap()["run_id"]
        .as_str()
        .unwrap()
        .to_string()
}

/// What the script node wrote, once it completed.
async fn script_output(daemon: &TestDaemon, run_id: &str) -> String {
    wait_run(daemon, run_id, "worker completed", |run| {
        assert_ne!(run["nodes"]["worker"]["status"], "failed", "{run}");
        run["nodes"]["worker"]["status"] == "completed"
    })
    .await;
    std::fs::read_to_string(
        daemon
            .repo_root()
            .join(".pdo/runs")
            .join(run_id)
            .join("worktree/.pdo/artifacts/worker/iter-1/out/output.md"),
    )
    .unwrap()
}

#[tokio::test]
async fn a_script_node_reads_the_source_branch_and_each_secondary_s_base() {
    ensure_pdo_on_path();
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let lib_dir = tempfile::tempdir().unwrap();
    let lib = lib_dir.path().join("lib");
    git_init(&lib).unwrap();
    git(&lib, &["branch", "dev"]);

    let run_id = launch(
        &daemon,
        "branches",
        json!({
            "target_repos": [
                { "repo": daemon.target_repo(), "base_branch": "integration/x" },
                { "repo": lib.to_string_lossy(), "base_branch": "dev" },
            ],
        }),
    )
    .await;
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    let alias = run["target_repos"][0]["alias"]
        .as_str()
        .unwrap()
        .to_string();

    let output = script_output(&daemon, &run_id).await;
    assert_eq!(
        output,
        format!("source=integration/x\nsecondaries={alias}=dev\n")
    );
}

#[tokio::test]
async fn without_a_named_branch_a_node_reads_the_default_the_run_retained() {
    ensure_pdo_on_path();
    let daemon = TestDaemon::spawn(seed).await.unwrap();

    // No remote: the Run is cut from the local HEAD's branch, and says so.
    let run_id = launch(&daemon, "branches", json!({})).await;
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["source_branch"], "main", "{run}");

    let output = script_output(&daemon, &run_id).await;
    assert_eq!(output, "source=main\nsecondaries=unset\n");
}

/// A file the agent node's session writes its environment to.
fn env_file() -> PathBuf {
    std::env::temp_dir().join(format!(
        "pdo-source-branch-env-{}-{}.txt",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

async fn read_when_written(file: &Path) -> String {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        if let Ok(text) = std::fs::read_to_string(file) {
            if !text.is_empty() {
                return text;
            }
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{} never written",
            file.display()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The prompt file `worker` read, under the Run's directory.
fn prompt_of(repo: &Path, run_id: &str) -> String {
    fn walk(dir: &Path) -> Option<PathBuf> {
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(found) = walk(&path) {
                    return Some(found);
                }
            } else if path.file_name().is_some_and(|f| f == "worker-iter-1.md") {
                return Some(path);
            }
        }
        None
    }
    let file = walk(&repo.join(".pdo/runs").join(run_id)).expect("the prompt is written");
    std::fs::read_to_string(file).unwrap()
}

#[tokio::test]
async fn an_agent_node_receives_the_source_branch_and_its_preamble_names_it() {
    let env_file = env_file();
    let daemon = TestDaemon::spawn_with_override(
        seed,
        Some(format!(
            "env > '{0}.part' && mv '{0}.part' '{0}'; exec sleep 600",
            env_file.display()
        )),
    )
    .await
    .unwrap();

    let run_id = launch(&daemon, "solo", json!({ "source_branch": "integration/x" })).await;
    let env = read_when_written(&env_file).await;
    let _ = std::fs::remove_file(&env_file);
    assert!(
        env.lines()
            .any(|line| line == "PDO_SOURCE_BRANCH=integration/x"),
        "{env}"
    );
    assert!(
        !env.contains("PDO_SECONDARY_BASE_BRANCHES="),
        "a Run without secondary sets no base variable: {env}"
    );
    let prompt = prompt_of(daemon.repo_root(), &run_id);
    assert!(
        prompt.contains(
            "Your Run started from the branch `integration/x` (also in `PDO_SOURCE_BRANCH`): \
             the base of your diffs and checks.\n"
        ),
        "{prompt}"
    );
}
