//! The **branche source par défaut** (ADR draft-la-branche-source-par-
//! defaut-est-distante), against the real daemon, the real `pdo` binary and
//! test repositories cloned from a local remote:
//!
//! - a launch naming no branch is cut from the default branch of the remote
//!   (`origin/HEAD`), fetched first, even when the local branch is behind;
//! - a branch the Projet fixes for the repository wins, cut from its tracking
//!   ref (`PATCH /projects/{id}/members`, `pdo project member branch`);
//! - a branch named in the launch is cut as it is, without a fetch;
//! - without a remote, the local HEAD, the Run saying why;
//! - `GET /repos/branches` answers the same default beside the list;
//! - the Review's refs compare to `origin/<branche source>` by default.

use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};

use crate::common::flow::{git_init, seed_solo};
use crate::common::TestDaemon;

async fn daemon() -> TestDaemon {
    TestDaemon::spawn(|repo| seed_solo(repo, &[("solo", false)]))
        .await
        .unwrap()
}

fn git(repo: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn commit(repo: &Path, file: &str) -> String {
    std::fs::write(repo.join(file), file).unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "-q", "-m", file]);
    git(repo, &["rev-parse", "HEAD"])
}

/// A remote with one commit, and a clone of it kept 2 commits behind: the
/// remote gained them after the clone, and nobody fetched since.
struct Behind {
    _dir: tempfile::TempDir,
    remote: std::path::PathBuf,
    clone: String,
    /// The remote's `main`, 2 commits ahead of the clone's.
    remote_main: String,
}

fn behind() -> Behind {
    let dir = tempfile::tempdir().unwrap();
    let remote = dir.path().join("remote");
    git_init(&remote).unwrap();
    let clone = dir.path().join("clone");
    git(
        dir.path(),
        &[
            "clone",
            "-q",
            remote.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    git(&clone, &["config", "user.email", "test@example.com"]);
    git(&clone, &["config", "user.name", "Test"]);
    std::fs::write(clone.join(".gitignore"), ".pdo/runs/\n").unwrap();
    commit(&remote, "one.txt");
    let remote_main = commit(&remote, "two.txt");
    Behind {
        clone: clone.to_string_lossy().into_owned(),
        remote,
        remote_main,
        _dir: dir,
    }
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

async fn create(daemon: &TestDaemon, body: Value) -> Value {
    let mut body = body;
    body["pipeline"] = json!("solo");
    body["input"] = json!("go");
    let (status, created) = send(daemon, reqwest::Method::POST, "/runs", body).await;
    assert_eq!(status, 201, "{created}");
    let run_id = created["run_id"].as_str().unwrap();
    daemon.get_json(&format!("/runs/{run_id}")).await
}

async fn pdo(daemon: &TestDaemon, args: &[&str]) -> (Option<i32>, String, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pdo"));
    cmd.args(args)
        .env("PDO_DAEMON_URL", daemon.url())
        .env_remove("PDO_RUN_ID")
        .env_remove("PDO_NODE_ID");
    let output = tokio::task::spawn_blocking(move || cmd.output().unwrap())
        .await
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn query(path: &str) -> String {
    path.replace('/', "%2F")
}

#[tokio::test]
async fn a_launch_without_branch_starts_from_the_fetched_remote_default() {
    let daemon = daemon().await;
    let repo = behind();
    let local_main = git(Path::new(&repo.clone), &["rev-parse", "main"]);

    // The form's list names the default beside the branches; the fetch
    // counts the commits the local branch misses.
    let list = daemon
        .get_json(&format!("/repos/branches?path={}", query(&repo.clone)))
        .await;
    assert_eq!(list["default_source"]["name"], "origin/main", "{list}");
    assert_eq!(list["default_source"]["kind"], "remote");
    assert_eq!(list["default_source"]["local"], "main");
    let (status, fetched) = send(
        &daemon,
        reqwest::Method::POST,
        &format!("/repos/fetch?path={}", query(&repo.clone)),
        Value::Null,
    )
    .await;
    assert_eq!(status, 200, "{fetched}");
    assert_eq!(fetched["default_source"]["ahead_of_local"], 2, "{fetched}");
    // Its tip's date and subject, for the quick pick's Default row.
    assert!(
        fetched["default_source"]["last_commit_at"].is_string(),
        "{fetched}"
    );
    assert!(
        fetched["default_source"]["last_commit_subject"].is_string(),
        "{fetched}"
    );

    // Fetched again before the cut: a commit pushed since the form opened.
    let newest = commit(&repo.remote, "three.txt");
    let run = create(&daemon, json!({ "target_repo": repo.clone })).await;
    assert_eq!(run["source_branch"], "origin/main", "{run}");
    assert_eq!(run["fork_sha"], json!(newest));
    assert_ne!(run["fork_sha"], json!(local_main));
    assert!(
        run.get("source_fetch_error").is_none_or(Value::is_null),
        "{run}"
    );
    assert_ne!(newest, repo.remote_main);

    // The Review compares to the remote source by default, the fork point
    // still offered.
    let run_id = run["run_id"]
        .as_str()
        .or(run["id"].as_str())
        .unwrap()
        .to_string();
    let refs = daemon.get_json(&format!("/runs/{run_id}/refs")).await;
    assert_eq!(refs["default_from"], "upstream", "{refs}");
    let ids: Vec<&str> = refs["refs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"fork") && ids.contains(&"source"), "{ids:?}");
}

#[tokio::test]
async fn a_chosen_local_branch_is_cut_as_it_is_without_a_fetch() {
    let daemon = daemon().await;
    let repo = behind();
    let local_main = git(Path::new(&repo.clone), &["rev-parse", "main"]);
    let run = create(
        &daemon,
        json!({ "target_repo": repo.clone, "source_branch": "main" }),
    )
    .await;
    assert_eq!(run["source_branch"], "main");
    assert_eq!(run["fork_sha"], json!(local_main));
    // Nothing fetched: the tracking ref is still where the clone left it.
    assert_eq!(
        git(Path::new(&repo.clone), &["rev-parse", "origin/main"]),
        local_main
    );
}

#[tokio::test]
async fn the_branch_a_projet_fixes_wins_from_its_tracking_ref() {
    let daemon = daemon().await;
    let repo = behind();
    git(&repo.remote, &["checkout", "-q", "-b", "develop"]);
    let develop = commit(&repo.remote, "develop.txt");
    git(&repo.remote, &["checkout", "-q", "main"]);

    let (status, project) = send(
        &daemon,
        reqwest::Method::POST,
        "/projects",
        json!({ "name": "Payments", "members": [repo.clone] }),
    )
    .await;
    assert_eq!(status, 201, "{project}");
    let id = project["id"].as_str().unwrap().to_string();

    let (status, project) = send(
        &daemon,
        reqwest::Method::PATCH,
        &format!("/projects/{id}/members"),
        json!({ "path": repo.clone, "source_branch": "develop" }),
    )
    .await;
    assert_eq!(status, 200, "{project}");
    assert_eq!(
        project["source_branches"],
        json!([{ "path": repo.clone, "branch": "develop" }])
    );
    let (status, _) = send(
        &daemon,
        reqwest::Method::PATCH,
        &format!("/projects/{id}/members"),
        json!({ "path": repo.clone }),
    )
    .await;
    assert_eq!(status, 400, "a body naming nothing to set");

    // The CLI, naming only the Projet: cut from origin/develop, fetched.
    let (code, stdout, stderr) = pdo(
        &daemon,
        &["run", "create", "solo", "--input", "go", "--project", &id],
    )
    .await;
    assert_eq!(code, Some(0), "{stderr}");
    let run_id = stdout
        .trim()
        .strip_prefix("Run ")
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or_else(|| panic!("no run id in {stdout}"))
        .to_string();
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["source_branch"], "origin/develop", "{run}");
    assert_eq!(run["fork_sha"], json!(develop));

    // The form reads the same default when told the fixed branch.
    let list = daemon
        .get_json(&format!(
            "/repos/branches?path={}&fixed=develop",
            query(&repo.clone)
        ))
        .await;
    assert_eq!(list["default_source"]["name"], "origin/develop", "{list}");
    assert_eq!(list["default_source"]["kind"], "fixed");

    // `pdo project member branch` without a branch: back to the remote's.
    let (code, stdout, stderr) =
        pdo(&daemon, &["project", "member", "branch", &id, &repo.clone]).await;
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains("remote default"), "{stdout}");
    let (code, stdout, stderr) = pdo(
        &daemon,
        &["project", "member", "branch", &id, &repo.clone, "develop"],
    )
    .await;
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains("source branch develop"), "{stdout}");
    let (_, shown, _) = pdo(&daemon, &["project", "show", &id]).await;
    assert!(
        shown.contains(&format!("source branches: {} (develop)", repo.clone)),
        "{shown}"
    );
}

#[tokio::test]
async fn without_a_remote_the_local_head_and_the_run_says_why() {
    let daemon = daemon().await;
    let dir = tempfile::tempdir().unwrap();
    git_init(dir.path()).unwrap();
    let path = dir.path().to_string_lossy().into_owned();
    let head = git(dir.path(), &["rev-parse", "HEAD"]);

    let list = daemon
        .get_json(&format!("/repos/branches?path={}", query(&path)))
        .await;
    assert_eq!(list["default_source"]["kind"], "local_head", "{list}");
    assert_eq!(list["default_source"]["name"], "main");

    let run = create(&daemon, json!({ "target_repo": path })).await;
    // The Run names the branch it started on, so its Info shows it.
    assert_eq!(run["source_branch"], "main", "{run}");
    assert_eq!(run["fork_sha"], json!(head));
    assert_eq!(run["source_fetch_error"]["kind"], "no_remote", "{run}");
    let run_id = run["run_id"]
        .as_str()
        .or(run["id"].as_str())
        .unwrap()
        .to_string();
    let refs = daemon.get_json(&format!("/runs/{run_id}/refs")).await;
    assert_eq!(refs["default_from"], "fork", "{refs}");
}

#[tokio::test]
async fn a_remote_added_by_hand_names_its_default_branch_after_the_fetch() {
    let daemon = daemon().await;
    let dir = tempfile::tempdir().unwrap();
    let remote = dir.path().join("remote");
    git_init(&remote).unwrap();
    git(&remote, &["checkout", "-q", "-b", "trunk"]);
    let trunk = commit(&remote, "trunk.txt");
    git(&remote, &["symbolic-ref", "HEAD", "refs/heads/trunk"]);
    let work = dir.path().join("work");
    git_init(&work).unwrap();
    git(
        &work,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    let path = work.to_string_lossy().into_owned();

    let run = create(&daemon, json!({ "target_repo": path })).await;
    assert_eq!(run["source_branch"], "origin/trunk", "{run}");
    assert_eq!(run["fork_sha"], json!(trunk));
}
