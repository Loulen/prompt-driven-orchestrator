//! The launch defaults of a Projet (CONTEXT.md § *Rôle de dépôt*), against
//! the real daemon and the real `pdo` binary:
//!
//! - `PATCH /projects/{id}/members` sets the role of a member, and the
//!   Projet answers its included repositories with their mode; a new primary
//!   leaves the former one included, writable; the primary cannot be demoted;
//! - `POST /runs` and `pdo run create --project` naming no repository launch
//!   on the primary and the included ones, in their mode; a named repository
//!   wins; a Projet without a repository is refused, named;
//! - `pdo project member role` sets a role, `pdo project show` prints it.

use std::process::Command;

use serde_json::{json, Value};

use crate::common::flow::{git_init, seed_solo};
use crate::common::TestDaemon;

async fn daemon() -> TestDaemon {
    TestDaemon::spawn(|repo| seed_solo(repo, &[("solo", false)]))
        .await
        .unwrap()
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

/// A git repository with one commit, kept alive by the returned guard.
fn repository() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    git_init(dir.path()).unwrap();
    let path = dir.path().to_string_lossy().into_owned();
    (dir, path)
}

async fn projet(daemon: &TestDaemon, name: &str, repos: &[&str]) -> String {
    let (status, project) = send(
        daemon,
        reqwest::Method::POST,
        "/projects",
        json!({ "name": name, "members": repos }),
    )
    .await;
    assert_eq!(status, 201, "{project}");
    project["id"].as_str().unwrap().to_string()
}

async fn set_role(daemon: &TestDaemon, id: &str, path: &str, role: &str) -> (u16, Value) {
    send(
        daemon,
        reqwest::Method::PATCH,
        &format!("/projects/{id}/members"),
        json!({ "path": path, "role": role }),
    )
    .await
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

/// The repositories of the Run `run_id`: its primary, then each secondary
/// with its mode.
async fn repos_of(daemon: &TestDaemon, run_id: &str) -> (String, Vec<(String, bool)>) {
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    let secondaries = run["target_repos"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|pin| {
            (
                pin["repo"].as_str().unwrap().to_string(),
                pin["read_only"].as_bool().unwrap_or(false),
            )
        })
        .collect();
    (
        run["target_repo"].as_str().unwrap().to_string(),
        secondaries,
    )
}

#[tokio::test]
async fn the_roles_of_the_members_are_set_and_read_back() {
    let daemon = daemon().await;
    let primary = daemon.target_repo();
    let (_api, api) = repository();
    let (_docs, docs) = repository();
    let id = projet(&daemon, "Payments", &[&primary, &api, &docs]).await;

    let fresh = daemon.get_json(&format!("/projects/{id}")).await;
    assert!(
        fresh.get("included").is_none(),
        "nothing included at first: {fresh}"
    );

    let (status, _) = set_role(&daemon, &id, &docs, "included_read_only").await;
    assert_eq!(status, 200);
    let (status, project) = set_role(&daemon, &id, &api, "included_read_write").await;
    assert_eq!(status, 200, "{project}");
    assert_eq!(project["primary_repo"], json!(primary));
    assert_eq!(
        project["included"],
        json!([
            { "path": api, "read_only": false },
            { "path": docs, "read_only": true },
        ])
    );

    // A new primary: the former one is included, writable.
    let (status, project) = set_role(&daemon, &id, &api, "primary").await;
    assert_eq!(status, 200, "{project}");
    assert_eq!(project["primary_repo"], json!(api));
    assert_eq!(
        project["included"],
        json!([
            { "path": primary, "read_only": false },
            { "path": docs, "read_only": true },
        ])
    );

    // The primary cannot be demoted; a stranger has no role.
    let (status, refusal) = set_role(&daemon, &id, &api, "not_included").await;
    assert_eq!(status, 400);
    assert!(
        refusal["error"].as_str().unwrap().contains("primary"),
        "{refusal}"
    );
    let (status, _) = set_role(&daemon, &id, "/nowhere", "primary").await;
    assert_eq!(status, 400);
    let (status, _) = set_role(&daemon, &id, &docs, "everything").await;
    assert_eq!(status, 422, "an unknown role is a malformed body");
}

#[tokio::test]
async fn a_launch_naming_only_the_projet_receives_its_defaults() {
    let daemon = daemon().await;
    let primary = daemon.target_repo();
    let (_api, api) = repository();
    let (_docs, docs) = repository();
    let (_infra, infra) = repository();
    let id = projet(&daemon, "Payments", &[&primary, &api, &docs, &infra]).await;

    // Migrated as it is: the primary alone.
    let (status, created) = send(
        &daemon,
        reqwest::Method::POST,
        "/runs",
        json!({ "pipeline": "solo", "input": "go", "project_id": id }),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    let run_id = created["run_id"].as_str().unwrap();
    assert_eq!(repos_of(&daemon, run_id).await, (primary.clone(), vec![]));

    set_role(&daemon, &id, &api, "included_read_write").await;
    set_role(&daemon, &id, &docs, "included_read_only").await;

    let (status, created) = send(
        &daemon,
        reqwest::Method::POST,
        "/runs",
        json!({ "pipeline": "solo", "input": "go", "project_id": id }),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    let (run_primary, secondaries) = repos_of(&daemon, created["run_id"].as_str().unwrap()).await;
    assert_eq!(run_primary, primary);
    assert_eq!(
        secondaries,
        vec![(api.clone(), false), (docs.clone(), true)]
    );

    // The CLI, without --target-repo: the same repositories.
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
    let (run_primary, secondaries) = repos_of(&daemon, &run_id).await;
    assert_eq!(run_primary, primary);
    assert_eq!(
        secondaries,
        vec![(api.clone(), false), (docs.clone(), true)]
    );

    // A named repository wins: no default joins it.
    let (code, stdout, stderr) = pdo(
        &daemon,
        &[
            "run",
            "create",
            "solo",
            "--input",
            "go",
            "--project",
            &id,
            "--target-repo",
            &infra,
        ],
    )
    .await;
    assert_eq!(code, Some(0), "{stderr}");
    let run_id = stdout
        .trim()
        .strip_prefix("Run ")
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap()
        .to_string();
    assert_eq!(repos_of(&daemon, &run_id).await, (infra.clone(), vec![]));
}

#[tokio::test]
async fn a_projet_without_repository_is_refused_named() {
    let daemon = daemon().await;
    let id = projet(&daemon, "Empty", &[]).await;
    let (status, refusal) = send(
        &daemon,
        reqwest::Method::POST,
        "/runs",
        json!({ "pipeline": "solo", "input": "go", "project_id": id }),
    )
    .await;
    assert_eq!(status, 400, "{refusal}");
    assert!(
        refusal["error"].as_str().unwrap()
            == "project `Empty` has no repository: add one to it, or name the repository \
                to work in (target_repo)",
        "{refusal}"
    );
    let runs = daemon.get_json("/runs").await;
    assert_eq!(runs.as_array().map_or(0, Vec::len), 0, "no Run: {runs}");
}

#[tokio::test]
async fn the_cli_sets_a_role_and_shows_the_included() {
    let daemon = daemon().await;
    let primary = daemon.target_repo();
    let (_docs, docs) = repository();
    let id = projet(&daemon, "Payments", &[&primary, &docs]).await;

    let (code, stdout, stderr) = pdo(
        &daemon,
        &[
            "project",
            "member",
            "role",
            &id,
            &docs,
            "included-read-only",
        ],
    )
    .await;
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains(&docs), "{stdout}");
    let (code, stdout, _) = pdo(&daemon, &["project", "show", &id]).await;
    assert_eq!(code, Some(0));
    assert!(
        stdout.contains(&format!("included: {docs} (read-only)")),
        "{stdout}"
    );
    let (code, _, stderr) = pdo(
        &daemon,
        &["project", "member", "role", &id, &primary, "not-included"],
    )
    .await;
    assert_ne!(code, Some(0));
    assert!(stderr.contains("primary"), "{stderr}");
}
