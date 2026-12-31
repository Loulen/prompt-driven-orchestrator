//! The **Run en préparation** (CORE-441): a Run its Affectation puts on a
//! provided Runner is answered at once; that Runner clones it afterwards.
//! The test extension's Runner clones as `Runners::clone_as` says (slow,
//! failing).
//!
//! - while the clone lasts, `POST /runs` has answered, the Run `preparing` on
//!   its Runner (`cloning`), in its detail, the list and `pdo run status`; no
//!   node, no Pipeline Manager; once cloned, its first node starts and the Run
//!   completes;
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

/// A clone held until the test releases it ([`release_clones`]): what answers
/// meanwhile did not wait for it. Longer than any of these tests lasts.
const HELD_CLONE_MS: u64 = 120_000;
/// What « at once » means while a clone is held: room for a loaded machine.
const AT_ONCE: Duration = Duration::from_secs(20);

/// Let the clone held by [`HELD_CLONE_MS`] go, and the next ones at once.
fn release_clones(f: &Fixture) {
    f.control.runners.clone_as(0, None);
}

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
async fn a_run_whose_clone_lasts_is_answered_at_once_then_starts_once_cloned() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    f.control.runners.clone_as(HELD_CLONE_MS, None);

    let (status, body, took) = post_run(&f.daemon).await;
    assert_eq!(status, 201, "{body}");
    assert!(took < AT_ONCE, "answered in {took:?}");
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

    release_clones(&f);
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
    f.control.runners.clone_as(HELD_CLONE_MS, None);

    let asked = Instant::now();
    let output = pdo(&f, create_args(&f, &[])).await;
    let took = asked.elapsed();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    assert!(
        stdout.contains(&format!("created, preparing on {RUNNER_NAME} · cloning")),
        "{stdout}"
    );
    assert!(took < AT_ONCE, "returned in {took:?}");

    let waiting = pdo(&f, create_args(&f, &["--wait-prepared"]));
    tokio::pin!(waiting);
    // Its Run is there, its clone held: the CLI still waits.
    let deadline = Instant::now() + AT_ONCE;
    while f.daemon.get_json("/runs").await.as_array().unwrap().len() < 2 {
        assert!(
            Instant::now() < deadline,
            "the second Run was never created"
        );
        tokio::select! {
            output = &mut waiting => panic!("returned before the clone: {output:?}"),
            () = tokio::time::sleep(Duration::from_millis(100)) => {}
        }
    }
    tokio::select! {
        output = &mut waiting => panic!("returned before the clone: {output:?}"),
        () = tokio::time::sleep(Duration::from_millis(500)) => {}
    }
    release_clones(&f);
    let output = waiting.await;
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
    f.control.runners.clone_as(HELD_CLONE_MS, None);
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
    assert!(asked.elapsed() < AT_ONCE, "fired in {:?}", asked.elapsed());
    assert_eq!(fired["fired"], true, "{fired}");
    let fires = f.daemon.get_json(&format!("/triggers/{id}/fires")).await;
    assert_eq!(
        fires[0]["outcome"], "fired",
        "started, not refused: {fires}"
    );
    let run_id = fires[0]["run_id"].as_str().expect("its Run").to_string();
    assert_eq!(run_state(&f.daemon, &run_id).await["status"], "preparing");
    release_clones(&f);
    let run = until_done(&f, &run_id).await;
    assert_eq!(run["status"], "completed", "{run:#}");
}

#[tokio::test]
async fn stopping_a_run_in_preparation_ends_it_without_starting_anything() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    f.control.runners.clone_as(HELD_CLONE_MS, None);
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
    release_clones(&f);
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

/// A daemon over `root`, its Runner's disk under `runner`.
pub(crate) async fn daemon_at(
    root: &std::path::Path,
    runner: &std::path::Path,
) -> (TestDaemon, Control) {
    ensure_pdo_on_path();
    let (extension, control) = TestExtension::new(Refusal::Nothing);
    control.runners.enable(RunnerSetup::under(runner));
    let daemon = TestDaemon::spawn_at_with_extensions(root, extension.boxed())
        .await
        .unwrap();
    (daemon, control)
}

/// A daemon over `root` on a runtime of its own, which a restart shuts down
/// whole: its background loops die with it, as with the process of a daemon.
/// Dropping the daemon alone stops only its server, and its loops, left
/// running in the test's process on the same `root`, would still act on the
/// Run the next daemon resumed.
pub(crate) fn daemon_on_its_own_runtime(
    root: &std::path::Path,
    runner: &std::path::Path,
) -> (tokio::runtime::Runtime, TestDaemon, Control) {
    let (root, runner) = (root.to_path_buf(), runner.to_path_buf());
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        let (daemon, control) = runtime.block_on(daemon_at(&root, &runner));
        (runtime, daemon, control)
    })
    .join()
    .unwrap()
}

/// Stop a daemon of [`daemon_on_its_own_runtime`] as its process killed, its
/// Runner cut from it. Its database closes first: what it was doing (a node
/// being launched) fails or panics as its link and its runtime go, and would
/// record that in the journal the next daemon reads.
pub(crate) async fn kill_daemon(
    runtime: tokio::runtime::Runtime,
    daemon: TestDaemon,
    control: &Control,
) {
    daemon.close_db().await;
    control.runners.cut(RUNNER, true);
    drop(daemon);
    runtime.shutdown_background();
}

#[tokio::test]
async fn a_restart_during_the_preparation_resumes_it() {
    let root = tempfile::tempdir().unwrap();
    seed(YAML, vec![("a", script("a")), ("b", script("b"))])(root.path()).unwrap();
    let (machine_a, machine_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (first_runtime, daemon, first_runner) =
        daemon_on_its_own_runtime(root.path(), machine_a.path());
    // Its Runner process stops when the test ends, passed or panicked.
    let _first_runner = first_runner.runners.guard();
    // A clone that outlasts the first daemon; its Runner process stays, as
    // a machine the daemon no longer talks to.
    first_runner.runners.clone_as(60_000, None);
    let run_id = preparing_run_on(&daemon, &root.path().to_string_lossy()).await;
    // The first daemon's preparation never hears back, and the daemon stops:
    // its tasks can neither fail the Run nor take its branch back.
    kill_daemon(first_runtime, daemon, &first_runner).await;

    // The next daemon resumes the preparation, on a Runner of its own (its
    // own disk: the first one may still be cloning on its own).
    let (daemon, control) = daemon_at(root.path(), machine_b.path()).await;
    let f = Fixture { daemon, control };
    // Resumed: cloned there, assigned, then run to its end.
    let run = until_done(&f, &run_id).await;
    assert_eq!(run["status"], "completed", "resumed, then ran: {run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    assert!(run["runner_workspace"].is_string(), "cloned there: {run:#}");
}
