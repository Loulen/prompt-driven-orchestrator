//! The Projet of the git operations of a Run on a Runner an extension
//! provides (CORE-759): `git_env` is told the Projet the Run was launched in
//! beside its creator, for every clone, push and fetch.
//!
//! - from the launch to the end of the Run, its secondary repository's clone
//!   included;
//! - after a daemon restarted during the preparation, or with a node in
//!   progress that is then relaunched;
//! - for a Run set aside, resumed by an answer after a restart;
//! - a Run in no Projet names none.
//!
//! The push of a Run's branch is asked as a `fetch`, on the remote it goes to.

use std::path::Path;
use std::time::{Duration, Instant};

use pdo_extension_api::{Actor, GitOperation, GitOperationKind};
use serde_json::{json, Value};

use crate::common::flow::git;
use crate::common::TestDaemon;
use crate::provided_runner::{
    events, fixture, script, seed, wait_for, wait_node, Fixture, AGENT_YAML, PIPELINE, YAML,
};
use crate::provided_runner_preparation::{daemon_at, daemon_on_its_own_runtime};
use crate::provided_runner_resume_point::{post, RUNNER_B};
use crate::provided_runner_set_aside::{self as set_aside, is_set_aside, resumed, waiting_in};
use crate::test_extension::runners::RUNNER;
use crate::test_extension::ACTOR_HEADER;

fn alice() -> Actor {
    Actor::Identified {
        namespace: "test".into(),
        id: "alice".into(),
    }
}

/// `POST path` as Alice; the id under `key` in what it created.
async fn created_by_alice(daemon: &TestDaemon, path: &str, body: Value, key: &str) -> String {
    let resp = reqwest::Client::new()
        .post(format!("{}{path}", daemon.url()))
        .header(ACTOR_HEADER, "alice")
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    assert_eq!(status, 201, "POST {path}: {body}");
    body[key].as_str().unwrap().to_string()
}

/// A Projet of the repositories `members`; its id.
async fn projet(daemon: &TestDaemon, members: &[&str]) -> String {
    let body = json!({ "name": "Payments", "members": members });
    created_by_alice(daemon, "/projects", body, "id").await
}

/// A Run Alice launches on `repo`, `more` in its request.
async fn launch(daemon: &TestDaemon, repo: &str, more: Value) -> String {
    let mut body = json!({ "pipeline": PIPELINE, "input": "hello", "target_repo": repo });
    body.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    created_by_alice(daemon, "/runs", body, "run_id").await
}

async fn completed(f: &Fixture, run_id: &str) -> Value {
    let run = wait_for(
        &f.daemon,
        run_id,
        "the Run to end",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    run
}

/// The operations `git_env` was asked about since the `since`th, every one
/// for Alice in `project`.
fn operations_in(f: &Fixture, since: usize, project: Option<&str>) -> Vec<GitOperation> {
    let asked = f.control.launch.git_asks().split_off(since);
    for operation in &asked {
        assert_eq!(operation.project.as_deref(), project, "{asked:#?}");
        assert_eq!(operation.actor, alice(), "{asked:#?}");
    }
    asked
}

/// The remotes `operations` of `kind` reached, in order.
fn urls(operations: &[GitOperation], kind: GitOperationKind) -> Vec<&str> {
    operations
        .iter()
        .filter(|o| o.kind == kind)
        .map(|o| o.url.as_str())
        .collect()
}

/// How many fetches of `remote` were asked before its clone (the push of the
/// branch, or the reset of the mirror) and after it (what its Runner pushed).
fn fetches_around_the_clone(operations: &[GitOperation], remote: &str) -> (usize, usize) {
    let of_remote: Vec<GitOperationKind> = operations
        .iter()
        .filter(|o| o.url == remote)
        .map(|o| o.kind)
        .collect();
    let clone = of_remote
        .iter()
        .position(|kind| *kind == GitOperationKind::Clone)
        .unwrap_or_else(|| panic!("no clone of {remote}: {operations:#?}"));
    (clone, of_remote.len() - clone - 1)
}

/// The `origin` of the repository [`seed`] makes in `root`.
fn remote_of(root: &Path) -> String {
    root.join("remote.git").to_string_lossy().into_owned()
}

/// A repository in `dir`, its commit on its bare `origin`; the `origin`.
fn secondary(dir: &Path) -> String {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
    std::fs::write(dir.join("lib.txt"), "lib\n").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "lib"]);
    let bare = dir.with_extension("git").to_string_lossy().into_owned();
    git(dir, &["init", "-q", "--bare", &bare]);
    git(dir, &["remote", "add", "origin", &bare]);
    git(dir, &["push", "-q", "origin", "main"]);
    bare
}

#[tokio::test]
async fn every_operation_of_a_run_in_a_project_names_it_to_the_end() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    let libs = tempfile::tempdir().unwrap();
    let lib = libs.path().join("lib");
    let lib_remote = secondary(&lib);
    let (repo, lib) = (f.daemon.target_repo(), lib.to_string_lossy().into_owned());
    let project = projet(&f.daemon, &[&repo, &lib]).await;

    let since = f.control.launch.git_asks().len();
    let more = json!({
        "project_id": project,
        "target_repos": [{ "repo": repo }, { "repo": lib }],
    });
    let run_id = launch(&f.daemon, &repo, more).await;
    let run = completed(&f, &run_id).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");

    let asked = operations_in(&f, since, Some(&project));
    let remote = remote_of(f.daemon.repo_root());
    assert_eq!(
        urls(&asked, GitOperationKind::Clone),
        [remote.as_str(), lib_remote.as_str()],
        "{asked:#?}"
    );
    let (before, after) = fetches_around_the_clone(&asked, &remote);
    // Before: the fetch of the creation, then the push of its branch.
    assert!(before >= 2 && after >= 1, "{asked:#?}");
}

#[tokio::test]
async fn the_operations_of_a_run_in_no_project_name_none() {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    let repo = f.daemon.target_repo();
    let run_id = launch(&f.daemon, &repo, json!({})).await;
    let run = completed(&f, &run_id).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    let asked = operations_in(&f, 0, None);
    let (before, after) = fetches_around_the_clone(&asked, &remote_of(f.daemon.repo_root()));
    assert!(before >= 1 && after >= 1, "{asked:#?}");
}

#[tokio::test]
async fn a_restart_during_the_preparation_keeps_the_project() {
    let root = tempfile::tempdir().unwrap();
    seed(YAML, vec![("a", script("a")), ("b", script("b"))])(root.path()).unwrap();
    let repo = root.path().to_string_lossy().into_owned();
    let (machine_a, machine_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (runtime, daemon, first) = daemon_on_its_own_runtime(root.path(), machine_a.path());
    let _first_runner = first.runners.guard();
    let project = projet(&daemon, &[&repo]).await;
    // A clone that outlasts the first daemon, which never hears back of it.
    first.runners.clone_as(60_000, None);
    let run_id = launch(&daemon, &repo, json!({ "project_id": project })).await;
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "preparing", "{run:#}");
    first.runners.cut(RUNNER, true);
    drop(daemon);
    runtime.shutdown_background();

    let (daemon, control) = daemon_at(root.path(), machine_b.path()).await;
    let f = Fixture { daemon, control };
    completed(&f, &run_id).await;
    let asked = operations_in(&f, 0, Some(&project));
    let (before, after) = fetches_around_the_clone(&asked, &remote_of(root.path()));
    assert!(before >= 1 && after >= 1, "{asked:#?}");
}

/// A script that waits for the file `gate`, then does as [`script`].
fn gated(node: &str, gate: &Path) -> String {
    script(node).replacen(
        "set -euo pipefail\n",
        &format!(
            "set -euo pipefail\nwhile [ ! -f '{}' ]; do sleep 0.05; done\n",
            gate.display()
        ),
        1,
    )
}

#[tokio::test]
async fn a_node_relaunched_after_a_restart_keeps_the_project() {
    let root = tempfile::tempdir().unwrap();
    let gates = tempfile::tempdir().unwrap();
    let gate = gates.path().join("open");
    seed(YAML, vec![("a", script("a")), ("b", gated("b", &gate))])(root.path()).unwrap();
    let repo = root.path().to_string_lossy().into_owned();
    let (machine_a, machine_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (runtime, daemon, first) = daemon_on_its_own_runtime(root.path(), machine_a.path());
    let first_runner = first.runners.guard();
    let project = projet(&daemon, &[&repo]).await;
    let run_id = launch(&daemon, &repo, json!({ "project_id": project })).await;
    wait_node(&daemon, &run_id, "a", "completed").await;
    wait_node(&daemon, &run_id, "b", "running").await;
    // `b` reads `running` before its launch. A runtime shut down under that
    // launch panics it, and the panic is recorded as the failure of the Run:
    // a daemon's process, killed whole, records nothing.
    daemon.terminal_tails_settled().await;
    first.runners.cut(RUNNER, true);
    drop(daemon);
    runtime.shutdown_background();
    // Its Runner goes with it: `b` ends nowhere but where it is relaunched.
    drop(first_runner);

    let (daemon, control) = daemon_at(root.path(), machine_b.path()).await;
    let f = Fixture { daemon, control };
    f.control.runners.relaunch_to(Some(RUNNER_B));
    // The Runner the restarted daemon reaches is another process: it goes
    // too, declared lost.
    let deadline = Instant::now() + Duration::from_secs(60);
    while !f.control.runners.running(RUNNER) {
        assert!(Instant::now() < deadline, "the Runner was never reached");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    f.control.runners.kill(RUNNER);
    let lost = |e: &Value| e["kind"] == "run_assigned" && e["payload"]["lost"].is_string();
    while !events(&f.daemon, &run_id).await.iter().any(lost) {
        assert!(Instant::now() < deadline, "the loss was never recorded");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    wait_node(&f.daemon, &run_id, "b", "interrupted").await;

    std::fs::write(&gate, "").unwrap();
    post(
        &f.daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "recover_node", "node_id": "b", "iter": 1 }),
    )
    .await;
    let run = completed(&f, &run_id).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let asked = operations_in(&f, 0, Some(&project));
    let (before, after) = fetches_around_the_clone(&asked, &remote_of(root.path()));
    assert!(before >= 1 && after >= 1, "{asked:#?}");
}

#[tokio::test]
async fn a_run_set_aside_then_resumed_after_a_restart_keeps_the_project() {
    let root = tempfile::tempdir().unwrap();
    seed(AGENT_YAML, vec![("w", "do it".to_string())])(root.path()).unwrap();
    let repo = root.path().to_string_lossy().into_owned();
    let f = set_aside::daemon_at(root.path()).await;
    let project = projet(&f.daemon, &[&repo]).await;
    let run_id = launch(&f.daemon, &repo, json!({ "project_id": project })).await;
    waiting_in(root.path(), &f, &run_id).await;
    is_set_aside(&f, &run_id).await;
    drop(f);

    let f = set_aside::daemon_at(root.path()).await;
    post(
        &f.daemon,
        &format!("/runs/{run_id}/nodes/w/reply"),
        json!({ "text": "red" }),
    )
    .await;
    resumed(&f, &run_id).await;
    completed(&f, &run_id).await;
    let asked = operations_in(&f, 0, Some(&project));
    let (_, after) = fetches_around_the_clone(&asked, &remote_of(root.path()));
    // Its branch is on the remote since before: cloned at once.
    assert!(after >= 1, "{asked:#?}");
}
