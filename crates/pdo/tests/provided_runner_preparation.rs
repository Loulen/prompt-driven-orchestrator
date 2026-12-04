//! The **Run en préparation** (CORE-441): a Run its Affectation puts on a
//! provided Runner is answered at once; that Runner clones it afterwards.
//! The test extension's Runner clones as `Runners::clone_as` says (slow,
//! failing).
//!
//! - a clone that lasts 10 s: `POST /runs` answers in less than a second,
//!   the Run `preparing` on its Runner (`cloning`), in its detail, the list
//!   and `pdo run status`; no node, no Pipeline Manager; then its first node
//!   starts and the Run completes;
//! - `pdo run create` answers at once the same way; `--wait-prepared` waits
//!   for the clone;
//! - a clone that fails (an unreadable repository) fails the Run with the
//!   cause in its journal and its status; no node starts; the provider frees
//!   its place; the CLI waiting for it exits `1`, a refused clone of the
//!   primary repository `5` with the named refusal;
//! - a Trigger's fire is recorded `fired` (« Started ») at the Affectation;
//! - stopping a Run en préparation ends it without starting anything, and
//!   it cannot be driven again in place;
//! - a daemon restarted during the preparation resumes it: none is left
//!   `preparing`.

use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::provided_runner::{
    events, fixture, remote_branch, run_state, script, seed, wait_for, Fixture, PIPELINE, YAML,
};
use crate::test_extension::runners::{RunnerSetup, RUNNER, RUNNER_NAME};
use crate::test_extension::{Control, Refusal, TestExtension};

/// How long a slow clone lasts.
const SLOW_CLONE_MS: u64 = 10_000;

/// What git says of a repository it cannot read.
const UNREADABLE: &str = "fatal: repository '/nowhere/remote.git' does not exist";

/// `POST /runs`: its status, its body, and how long it took.
async fn post_run(daemon: &TestDaemon) -> (u16, Value, Duration) {
    post_run_on(daemon, &daemon.target_repo()).await
}

/// `POST /runs` on the repository `repo`.
async fn post_run_on(daemon: &TestDaemon, repo: &str) -> (u16, Value, Duration) {
    let asked = Instant::now();
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .json(&json!({
            "pipeline": PIPELINE,
            "input": "hello",
            "target_repo": repo,
        }))
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    let body = resp.json().await.unwrap_or(Value::Null);
    (status, body, asked.elapsed())
}

/// A Run created on the fixture, answered while it is prepared.
async fn preparing_run(daemon: &TestDaemon) -> String {
    preparing_run_on(daemon, &daemon.target_repo()).await
}

async fn preparing_run_on(daemon: &TestDaemon, repo: &str) -> String {
    let (status, body, _) = post_run_on(daemon, repo).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["preparation"]["runner_name"], RUNNER_NAME, "{body}");
    body["run_id"].as_str().unwrap().to_string()
}

async fn until_prepared(f: &Fixture, run_id: &str) -> Value {
    wait_for(
        &f.daemon,
        run_id,
        "the preparation to end",
        Duration::from_secs(90),
        |r| r["status"] != "preparing",
    )
    .await
}

async fn until_done(f: &Fixture, run_id: &str) -> Value {
    wait_for(
        &f.daemon,
        run_id,
        "the Run to end",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await
}

/// Whether a node of the Run started.
async fn a_node_started(f: &Fixture, run_id: &str) -> bool {
    events(&f.daemon, run_id)
        .await
        .iter()
        .any(|e| e["kind"] == "node_started")
}

/// `pdo <args>` against the fixture's daemon, outside any node.
async fn pdo(f: &Fixture, args: Vec<String>) -> std::process::Output {
    let url = f.daemon.url();
    tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_pdo"))
            .args(args)
            .env("PDO_DAEMON_URL", url)
            .env_remove("PDO_RUN_ID")
            .env_remove("PDO_NODE_ID")
            .output()
            .unwrap()
    })
    .await
    .unwrap()
}

fn create_args(f: &Fixture, more: &[&str]) -> Vec<String> {
    [
        "run",
        "create",
        PIPELINE,
        "--input",
        "hello",
        "--target-repo",
    ]
    .into_iter()
    .map(String::from)
    .chain([f.daemon.target_repo()])
    .chain(more.iter().map(|s| s.to_string()))
    .collect()
}

#[tokio::test]
async fn a_run_whose_clone_lasts_ten_seconds_is_answered_at_once_then_starts_once_cloned() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    f.control.runners.clone_as(SLOW_CLONE_MS, None);

    let (status, body, took) = post_run(&f.daemon).await;
    assert_eq!(status, 201, "{body}");
    assert!(took < Duration::from_secs(1), "answered in {took:?}");
    assert_eq!(body["preparation"]["runner"], RUNNER, "{body}");
    assert_eq!(body["preparation"]["phase"], "cloning", "{body}");
    let run_id = body["run_id"].as_str().unwrap().to_string();

    // Read as prepared everywhere a Run is read: its detail, the list, the CLI.
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["status"], "preparing", "{run:#}");
    assert_eq!(run["preparation"]["runner_name"], RUNNER_NAME, "{run:#}");
    assert_eq!(run["has_manager"], false, "{run:#}");
    let list = f.daemon.get_json("/runs").await;
    let listed = list
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["run_id"] == run_id.as_str())
        .cloned()
        .expect("listed");
    assert_eq!(listed["status"], "preparing", "{listed:#}");
    assert_eq!(listed["preparation"]["phase"], "cloning", "{listed:#}");
    let status = pdo(&f, vec!["run".into(), "status".into(), run_id.clone()]).await;
    let line = String::from_utf8_lossy(&status.stdout);
    assert!(
        line.contains(&format!("{run_id} preparing on {RUNNER_NAME} · cloning")),
        "{line}"
    );
    // Nothing starts before the clone: no node, no Pipeline Manager.
    assert!(!a_node_started(&f, &run_id).await);
    let manager = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/manager/start", f.daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(manager.status(), 409, "no Manager before the clone");

    let run = until_done(&f, &run_id).await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    assert!(run.get("preparation").is_none(), "{run:#}");
    // Its journal: prepared, then assigned once cloned, then its first node.
    let kinds: Vec<String> = events(&f.daemon, &run_id)
        .await
        .iter()
        .filter_map(|e| e["kind"].as_str().map(String::from))
        .filter(|k| ["run_preparing", "run_assigned", "node_started"].contains(&k.as_str()))
        .collect();
    assert_eq!(
        &kinds[..3],
        ["run_preparing", "run_assigned", "node_started"],
        "{kinds:?}"
    );
}

#[tokio::test]
async fn the_cli_answers_at_once_and_waits_for_the_clone_when_asked() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    f.control.runners.clone_as(3_000, None);

    let asked = Instant::now();
    let output = pdo(&f, create_args(&f, &[])).await;
    let took = asked.elapsed();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    assert!(
        stdout.contains(&format!("created, preparing on {RUNNER_NAME} · cloning")),
        "{stdout}"
    );
    assert!(took < Duration::from_millis(2_500), "returned in {took:?}");

    let output = pdo(&f, create_args(&f, &["--wait-prepared"])).await;
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    let run_id = stdout
        .split_whitespace()
        .nth(1)
        .expect("Run <id> created")
        .to_string();
    assert!(
        stdout.contains(&format!("Run {run_id} prepared")),
        "{stdout}"
    );
    let run = run_state(&f.daemon, &run_id).await;
    assert_ne!(run["status"], "preparing", "{run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");
}

#[tokio::test]
async fn an_unreadable_repository_fails_the_run_with_the_cause_of_its_clone() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    f.control.runners.clone_as(0, Some(UNREADABLE));

    let run_id = preparing_run(&f.daemon).await;
    let run = until_prepared(&f, &run_id).await;
    assert_eq!(run["status"], "failed", "{run:#}");
    let reason = run["failure_reason"].as_str().unwrap_or_default();
    assert!(
        reason.contains(&format!(
            "the Runner `{RUNNER_NAME}` could not take the Run"
        )) && reason.contains("does not exist"),
        "{reason}"
    );
    // In its journal too, and no node started.
    let failed = events(&f.daemon, &run_id)
        .await
        .into_iter()
        .find(|e| e["kind"] == "run_failed")
        .expect("run_failed in the journal");
    assert_eq!(failed["payload"]["reason"], reason);
    assert!(!a_node_started(&f, &run_id).await);
    // The provider frees the place; the branch pushed for it is gone.
    assert!(f.control.runners.forgotten().contains(&run_id));
    assert_eq!(remote_branch(f.daemon.repo_root(), &run_id), None);
    // `pdo run status` says why.
    let status = pdo(&f, vec!["run".into(), "status".into(), run_id.clone()]).await;
    let line = String::from_utf8_lossy(&status.stdout);
    assert!(
        line.contains("failed") && line.contains("does not exist"),
        "{line}"
    );

    // The CLI waiting for the preparation exits 1 with the cause.
    let output = pdo(&f, create_args(&f, &["--wait-prepared"])).await;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("does not exist"), "{stderr}");
}

#[tokio::test]
async fn a_primary_clone_refused_fails_the_run_with_the_named_refusal() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    f.control.launch.set_git_hint(
        "local_operator",
        Some("Store a token in your profile.".into()),
    );
    f.control.runners.clone_as(
        0,
        Some("fatal: Authentication failed for 'https://git.example.test/acme/app.git/'"),
    );

    let run_id = preparing_run(&f.daemon).await;
    let run = until_prepared(&f, &run_id).await;
    assert_eq!(run["status"], "failed", "{run:#}");
    let reason = run["failure_reason"].as_str().unwrap_or_default();
    assert!(
        reason.starts_with("The Run is refused: the daemon's git credentials were refused for ")
            && reason.contains("while cloning ")
            && reason.ends_with("Store a token in your profile."),
        "{reason}"
    );
    assert!(!a_node_started(&f, &run_id).await);

    let output = pdo(&f, create_args(&f, &["--wait-prepared"])).await;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(5), "{stderr}");
    assert!(
        stderr.contains("error: The Run is refused: the daemon's git credentials"),
        "{stderr}"
    );
}

#[tokio::test]
async fn a_fire_of_a_trigger_is_started_at_the_affectation() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    f.control.runners.clone_as(SLOW_CLONE_MS, None);
    let client = reqwest::Client::new();
    let trigger: Value = client
        .post(format!("{}/triggers", f.daemon.url()))
        .json(&json!({
            "name": "nightly",
            "pipeline_id": PIPELINE,
            "cron": "0 3 * * *",
            "input_template": "go",
            "target_repo": f.daemon.target_repo(),
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = trigger["id"].as_str().expect("a Trigger").to_string();
    let asked = Instant::now();
    let fired: Value = client
        .post(format!("{}/triggers/{id}/fire", f.daemon.url()))
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        asked.elapsed() < Duration::from_secs(2),
        "fired in {:?}",
        asked.elapsed()
    );
    assert_eq!(fired["fired"], true, "{fired}");
    let fires = f.daemon.get_json(&format!("/triggers/{id}/fires")).await;
    assert_eq!(
        fires[0]["outcome"], "fired",
        "started, not refused: {fires}"
    );
    let run_id = fires[0]["run_id"].as_str().expect("its Run").to_string();
    assert_eq!(run_state(&f.daemon, &run_id).await["status"], "preparing");
    let run = until_done(&f, &run_id).await;
    assert_eq!(run["status"], "completed", "{run:#}");
}

#[tokio::test]
async fn stopping_a_run_in_preparation_ends_it_without_starting_anything() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    f.control.runners.clone_as(3_000, None);
    let run_id = preparing_run(&f.daemon).await;
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/commands", f.daemon.url()))
        .json(&json!({ "kind": "cancel_run" }))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{}", resp.status());
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["status"], "halted", "{run:#}");
    assert_eq!(run["never_had_a_runner"], true, "{run:#}");

    // Its clone ends: the Runner frees it, nothing starts.
    let deadline = Instant::now() + Duration::from_secs(30);
    while !f.control.runners.forgotten().contains(&run_id) {
        assert!(Instant::now() < deadline, "the provider was never told");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["status"], "halted", "{run:#}");
    assert!(!a_node_started(&f, &run_id).await);
    for kind in ["reopen_run", "resume_run"] {
        let resp = reqwest::Client::new()
            .post(format!("{}/runs/{run_id}/commands", f.daemon.url()))
            .json(&json!({ "kind": kind }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 409, "{kind}");
    }
}

/// A daemon over `root`, its Runner enabled under `root`.
async fn daemon_at(root: &std::path::Path) -> (TestDaemon, Control) {
    ensure_pdo_on_path();
    let (extension, control) = TestExtension::new(Refusal::Nothing);
    control.runners.enable(RunnerSetup::under(root));
    let daemon = TestDaemon::spawn_at_with_extensions(root, extension.boxed())
        .await
        .unwrap();
    (daemon, control)
}

#[tokio::test]
async fn a_restart_during_the_preparation_resumes_it() {
    let root = tempfile::tempdir().unwrap();
    seed(YAML, vec![("a", script("a")), ("b", script("b"))])(root.path()).unwrap();
    let (daemon, first_runner) = daemon_at(root.path()).await;
    // A clone that outlasts the first daemon; its Runner process stays, as
    // a machine the daemon no longer talks to.
    first_runner.runners.clone_as(60_000, None);
    let run_id = preparing_run_on(&daemon, &root.path().to_string_lossy()).await;
    drop(daemon);
    // The next clones go at once (the Runners share the same `$HOME`).
    first_runner.runners.clone_as(0, None);

    // The next daemon resumes the preparation, with its own Runner process.
    let (daemon, control) = daemon_at(root.path()).await;
    let f = Fixture { daemon, control };
    // Resumed: cloned there, assigned, its first node started. Not run to
    // its end: the first daemon's Runner process, kept alive on purpose in
    // this same test process, gets in the way of the agents' calls.
    let run = until_prepared(&f, &run_id).await;
    assert_ne!(run["status"], "failed", "resumed, not failed: {run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    assert!(run["runner_workspace"].is_string(), "cloned there: {run:#}");
    wait_for(
        &f.daemon,
        &run_id,
        "its first node to start",
        Duration::from_secs(60),
        |r| !r["nodes"]["a"]["status"].is_null() && r["nodes"]["a"]["status"] != "pending",
    )
    .await;
    first_runner.runners.stop_all();
}
