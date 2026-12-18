//! CORE-383 — the Racine des Runs and the Run sans dépôt, over HTTP.
//!
//! - Set, the Racine des Runs puts a NEW Run's folders under
//!   `<root>/<repository name>/<id>/`: worktree, run-scoped pipeline; its teardown
//!   reads the folder the Run froze, never the setting again.
//! - A Run created before the setting keeps its folder and is cleaned there.
//! - A Run sans dépôt, asked for (`no_repo`), in a Projet: its script node works
//!   in `work/`, it ends with its artifact, no branch, no refs; its teardown
//!   removes its folder.
//! - Refusals: no Projet (400), a repository named beside `no_repo` (400), no
//!   repository and no `no_repo` (400, ADR-0033 unchanged).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::flow::git_init;
use crate::common::{ensure_pdo_on_path, TestDaemon};

const PIPELINE: &str = "veille";
const NODE: &str = "notify";

const PIPELINE_YAML: &str = r#"name: veille
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: notify
    name: notify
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
    target: { node: notify, port: in }
  - source: { node: notify, port: out }
    target: { node: end, port: result }
"#;

/// The script writes where it works and its output: a Run sans dépôt has no git,
/// so it must not need one.
const SCRIPT: &str = "#!/usr/bin/env bash\nset -euo pipefail\n\
    pwd > WHERE\n\
    printf 'veille faite\\n' > \"$PDO_OUTPUT_OUT\"\n";

fn seed(repo: &Path) -> anyhow::Result<()> {
    let dir = repo.join(".pdo").join("pipelines");
    std::fs::create_dir_all(dir.join(format!("{PIPELINE}.prompts")))?;
    std::fs::write(dir.join(format!("{PIPELINE}.yaml")), PIPELINE_YAML)?;
    std::fs::write(
        dir.join(format!("{PIPELINE}.prompts"))
            .join(format!("{NODE}.md")),
        SCRIPT,
    )?;
    git_init(repo)
}

async fn daemon() -> TestDaemon {
    ensure_pdo_on_path();
    TestDaemon::spawn(seed).await.unwrap()
}

async fn send(
    daemon: &TestDaemon,
    method: reqwest::Method,
    path: &str,
    body: Value,
) -> (u16, Value) {
    let resp = reqwest::Client::new()
        .request(method, format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

async fn set_runs_root(daemon: &TestDaemon, root: &str) {
    let (status, body) = send(
        daemon,
        reqwest::Method::PUT,
        "/settings",
        json!({ "runs_root": root }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
}

async fn create(daemon: &TestDaemon, mut body: Value) -> (u16, Value) {
    body["pipeline"] = json!(PIPELINE);
    body["input"] = json!("go");
    send(daemon, reqwest::Method::POST, "/runs", body).await
}

async fn create_ok(daemon: &TestDaemon, body: Value) -> String {
    let (status, created) = create(daemon, body).await;
    assert_eq!(status, 201, "{created}");
    created["run_id"].as_str().unwrap().to_string()
}

async fn project(daemon: &TestDaemon) -> String {
    let (status, project) = send(
        daemon,
        reqwest::Method::POST,
        "/projects",
        json!({ "name": "Veille", "members": [daemon.target_repo()] }),
    )
    .await;
    assert_eq!(status, 201, "{project}");
    project["id"].as_str().unwrap().to_string()
}

async fn wait_completed(daemon: &TestDaemon, run_id: &str) -> Value {
    let started = std::time::Instant::now();
    let mut run = Value::Null;
    while started.elapsed() < Duration::from_secs(30) {
        run = daemon.get_json(&format!("/runs/{run_id}")).await;
        if matches!(run["status"].as_str(), Some("completed" | "failed")) {
            return run;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    run
}

/// Archive `run_id`, forced: its node's commit is merged nowhere (a work not
/// retained), and where the teardown cleans is what these tests read.
async fn cleanup(daemon: &TestDaemon, run_id: &str) {
    let (status, body) = send(
        daemon,
        reqwest::Method::POST,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "cleanup_run", "force": true }),
    )
    .await;
    assert!((200..300).contains(&status), "cleanup_run: {status} {body}");
    daemon.teardowns_settled().await;
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "archived", "{run}");
}

fn branches(repo: &Path, run_id: &str) -> String {
    let out = Command::new("git")
        .args(["branch", "--list", &format!("pdo/*{run_id}*")])
        .current_dir(repo)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn repo_name(daemon: &TestDaemon) -> String {
    daemon
        .repo_root()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

#[tokio::test]
async fn a_new_run_lives_under_the_runs_root_and_is_cleaned_there() {
    let daemon = daemon().await;
    let root = tempfile::tempdir().unwrap();
    set_runs_root(&daemon, &format!("{}/", root.path().display())).await;
    let settings = daemon.get_json("/settings").await;
    assert_eq!(
        settings["runs_root"]["effective"],
        root.path().to_string_lossy().as_ref(),
        "stored without its trailing /"
    );

    let run_id = create_ok(&daemon, json!({ "target_repo": daemon.target_repo() })).await;
    let run_dir: PathBuf = root.path().join(repo_name(&daemon)).join(&run_id);
    let run = wait_completed(&daemon, &run_id).await;
    assert_eq!(run["status"], "completed", "{run}");
    assert_eq!(
        run["run_dir"],
        run_dir.to_string_lossy().as_ref(),
        "frozen in its state"
    );
    assert!(run_dir.join("worktree").join("WHERE").is_file());
    assert!(
        run_dir.join("pipeline.yaml").is_file(),
        "its pipeline copy too"
    );
    assert!(
        !daemon.repo_root().join(".pdo/runs").join(&run_id).exists(),
        "nothing of it in the repository"
    );
    assert!(
        !branches(daemon.repo_root(), &run_id).is_empty(),
        "its branch is in the repository"
    );
    // The Diff reads the frozen worktree.
    let (status, refs) = send(
        &daemon,
        reqwest::Method::GET,
        &format!("/runs/{run_id}/refs"),
        Value::Null,
    )
    .await;
    assert_eq!(status, 200, "{refs}");

    cleanup(&daemon, &run_id).await;
    assert!(!run_dir.exists(), "its folder is gone");
    assert!(
        !root.path().join(repo_name(&daemon)).exists(),
        "the repository's folder under the root too, its last Run gone"
    );
    assert!(root.path().is_dir(), "the root itself stays");
    assert!(
        branches(daemon.repo_root(), &run_id).is_empty(),
        "its branches too"
    );
}

/// CORE-579: the Miroir des transcripts of a Run stays in its repository's
/// default folder whatever the Racine des Runs; its archive keeps it in the
/// Transcript gardé and leaves nothing of it in the repository.
#[tokio::test]
async fn the_mirror_of_a_run_under_the_runs_root_is_kept_and_does_not_leak() {
    let daemon = daemon().await;
    let root = tempfile::tempdir().unwrap();
    set_runs_root(&daemon, &root.path().to_string_lossy()).await;
    let run_id = create_ok(&daemon, json!({ "target_repo": daemon.target_repo() })).await;
    let run = wait_completed(&daemon, &run_id).await;
    assert_eq!(run["status"], "completed", "{run}");
    let in_repo = daemon.repo_root().join(".pdo/runs").join(&run_id);
    let conversation = in_repo.join("transcripts/-some-dir");
    std::fs::create_dir_all(&conversation).unwrap();
    std::fs::write(conversation.join("s.jsonl"), "{\"text\":\"hello\"}\n").unwrap();

    cleanup(&daemon, &run_id).await;
    assert!(!in_repo.exists(), "the mirror leaks in the repository");
    let durable = PathBuf::from(std::env::var("HOME").unwrap())
        .join(".pdo/runs")
        .join(&run_id);
    let kept = durable.join("transcripts/-some-dir/s.jsonl");
    assert_eq!(
        std::fs::read_to_string(&kept).unwrap(),
        "{\"text\":\"hello\"}\n"
    );
    let _ = std::fs::remove_dir_all(durable);
}

/// CORE-579: under a Racine des Runs, a mirror that cannot be kept stays, and
/// the Archivage incomplet names both the run dir and the mirror.
#[tokio::test]
async fn an_incomplete_archive_under_the_runs_root_names_the_mirror_it_leaves() {
    let daemon = daemon().await;
    let root = tempfile::tempdir().unwrap();
    set_runs_root(&daemon, &root.path().to_string_lossy()).await;
    let run_id = create_ok(&daemon, json!({ "target_repo": daemon.target_repo() })).await;
    let run = wait_completed(&daemon, &run_id).await;
    assert_eq!(run["status"], "completed", "{run}");
    let run_dir = root.path().join(repo_name(&daemon)).join(&run_id);
    let mirror = daemon
        .repo_root()
        .join(".pdo/runs")
        .join(&run_id)
        .join("transcripts");
    std::fs::create_dir_all(mirror.join("-some-dir")).unwrap();
    std::fs::write(mirror.join("-some-dir/s.jsonl"), "{}\n").unwrap();
    let durable = PathBuf::from(std::env::var("HOME").unwrap())
        .join(".pdo/runs")
        .join(&run_id);
    std::fs::create_dir_all(&durable).unwrap();
    std::fs::write(durable.join("transcripts"), "in the way").unwrap();

    cleanup(&daemon, &run_id).await;
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(
        run["archive_incomplete"]["left_on_disk"],
        json!([run_dir.to_string_lossy(), mirror.to_string_lossy()]),
        "{run:#}"
    );
    assert!(run_dir.is_dir() && mirror.join("-some-dir/s.jsonl").is_file());
    let _ = std::fs::remove_dir_all(durable);
    let _ = std::fs::remove_dir_all(daemon.repo_root().join(".pdo/runs").join(&run_id));
}

#[tokio::test]
async fn a_run_created_before_the_runs_root_stays_and_is_cleaned_in_place() {
    let daemon = daemon().await;
    let run_id = create_ok(&daemon, json!({ "target_repo": daemon.target_repo() })).await;
    let in_repo = daemon.repo_root().join(".pdo/runs").join(&run_id);
    let run = wait_completed(&daemon, &run_id).await;
    assert_eq!(run["status"], "completed", "{run}");
    assert!(
        run.get("run_dir").is_none(),
        "an empty root keeps the payload as it was: {run}"
    );
    assert!(in_repo.join("worktree").join("WHERE").is_file());

    let root = tempfile::tempdir().unwrap();
    set_runs_root(&daemon, &root.path().to_string_lossy()).await;
    cleanup(&daemon, &run_id).await;
    assert!(!in_repo.exists(), "cleaned where it was");
    assert!(branches(daemon.repo_root(), &run_id).is_empty());
}

#[tokio::test]
async fn a_run_without_repository_works_in_work_and_ends_with_its_artifacts() {
    let daemon = daemon().await;
    let project = project(&daemon).await;
    let root = tempfile::tempdir().unwrap();
    set_runs_root(&daemon, &root.path().to_string_lossy()).await;

    let run_id = create_ok(&daemon, json!({ "no_repo": true, "project_id": project })).await;
    let run_dir = root.path().join(&run_id);
    let work = run_dir.join("work");
    let run = wait_completed(&daemon, &run_id).await;
    assert_eq!(run["status"], "completed", "{run}");
    assert_eq!(run["no_repo"], true);
    assert!(
        run.get("target_repo").is_none(),
        "never the daemon's root: {run}"
    );
    assert_eq!(run["project_id"], project.as_str());

    let worked_in = std::fs::read_to_string(work.join("WHERE")).unwrap();
    assert_eq!(
        Path::new(worked_in.trim()).canonicalize().unwrap(),
        work.canonicalize().unwrap(),
        "the node worked in work/"
    );
    let artifact = work
        .join(".pdo/artifacts")
        .join(NODE)
        .join("iter-1/out/output.md");
    assert_eq!(std::fs::read_to_string(artifact).unwrap(), "veille faite\n");
    assert!(
        branches(daemon.repo_root(), &run_id).is_empty(),
        "no branch"
    );
    assert!(!daemon.repo_root().join(".pdo/runs").join(&run_id).exists());

    // Listed under no repository, never the daemon's.
    let list = daemon.get_json("/runs").await;
    let listed = list["runs"]
        .as_array()
        .or_else(|| list.as_array())
        .and_then(|runs| {
            runs.iter()
                .find(|r| r["run_id"] == run_id.as_str())
                .cloned()
        })
        .unwrap_or_else(|| panic!("run listed: {list}"));
    assert_eq!(listed["effective_repo"], "", "{listed}");
    // Nor on the reapable Runs: no repository, never the daemon's cwd.
    let reapable = daemon.get_json("/runs/reapable").await;
    let entry = reapable
        .as_array()
        .and_then(|runs| runs.iter().find(|r| r["run_id"] == run_id.as_str()))
        .unwrap_or_else(|| panic!("run reapable: {reapable}"));
    assert_eq!(entry["effective_repo"], "", "{entry}");

    // No refs, no diff, no Review.
    let (status, body) = send(
        &daemon,
        reqwest::Method::GET,
        &format!("/runs/{run_id}/refs"),
        Value::Null,
    )
    .await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "run_without_repository");
    // The raw diff refuses with the same JSON body, the same sentence.
    let (status, diff) = send(
        &daemon,
        reqwest::Method::GET,
        &format!("/runs/{run_id}/diff"),
        Value::Null,
    )
    .await;
    assert_eq!(status, 409, "{diff}");
    assert_eq!(diff, body);

    cleanup(&daemon, &run_id).await;
    assert!(!run_dir.exists(), "its folder is gone");
}

#[tokio::test]
async fn a_run_without_repository_is_refused_without_a_project_or_with_a_repository() {
    let daemon = daemon().await;
    let (status, body) = create(&daemon, json!({ "no_repo": true })).await;
    assert_eq!(status, 400, "{body}");
    assert!(
        body["error"].as_str().unwrap().contains("project"),
        "{body}"
    );

    let project = project(&daemon).await;
    let (status, body) = create(
        &daemon,
        json!({ "no_repo": true, "project_id": project, "target_repo": daemon.target_repo() }),
    )
    .await;
    assert_eq!(status, 400, "{body}");
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("names no repository"),
        "{body}"
    );

    // ADR-0033 unchanged: no repository and no `no_repo` is still a 400.
    let (status, body) = create(&daemon, json!({})).await;
    assert_eq!(status, 400, "{body}");
}

#[tokio::test]
async fn a_relative_runs_root_is_refused() {
    let daemon = daemon().await;
    let (status, body) = send(
        &daemon,
        reqwest::Method::PUT,
        "/settings",
        json!({ "runs_root": "runs" }),
    )
    .await;
    assert_eq!(status, 400, "{body}");
    let (status, _) = send(
        &daemon,
        reqwest::Method::PUT,
        "/settings",
        json!({ "runs_root": "" }),
    )
    .await;
    assert_eq!(status, 200);
    assert!(daemon.get_json("/settings").await["runs_root"]["effective"].is_null());
}
