//! The sessions of the extensions are Runs of one agent, on a real daemon with
//! the test extension and a real tmux:
//!
//! - in a folder of the machine, by default its Projet's, nothing of PDO is
//!   written there, no branch nor worktree is created;
//! - on a separate branch, it works in a copy;
//! - under an imposed Sandbox floor, a path is refused with its reason, which
//!   the extension knows in advance, and the Projet's repository is copied;
//! - a question asked in the harness's own dialog declares its wait, the choice
//!   lifts it, Escape keeps it;
//! - its Run takes no gesture of a Run: it never completes, and its extension
//!   alone drives it; who may not read the session reads nothing of it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::SinkExt;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use crate::common::flow::{git, git_init};
use crate::common::TestDaemon;
use crate::hosted_sessions::{
    call_as, daemon, delete_as, env_of, get_as, in_path, open_as, pdo_in_session, post_as,
    session_when, tree_of, var,
};
use crate::provided_runner::wait_for;
use crate::test_extension::Refusal;

/// What a hook hands `pdo` when the agent asks in its harness's dialog.
pub(crate) const QUESTION: &str = r#"{"hook_event_name":"PreToolUse","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Which database?"}]}}"#;

/// A Projet of the one repository `repo`: its id.
pub(crate) async fn project_of(daemon: &TestDaemon, repo: &Path) -> String {
    let body = json!({ "name": "Shop", "members": [repo] });
    let (status, project) = post_as(&daemon.url(), "/projects", "alice", Some(body)).await;
    assert_eq!(status, 201, "{project}");
    project["id"].as_str().unwrap().to_string()
}

/// A repository with a file nobody committed.
fn repository() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    git_init(repo.path()).unwrap();
    std::fs::write(repo.path().join("draft.md"), "not committed").unwrap();
    std::fs::write(repo.path().join("lib.rs"), "fn changed() {}\n").unwrap();
    repo
}

/// What a session could leave in `repo`: its status, its ignored files, its
/// branches, its worktrees, its hooks and its configuration.
fn traces(repo: &Path) -> Vec<String> {
    let mut hooks: Vec<_> = std::fs::read_dir(repo.join(".git/hooks"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    hooks.sort();
    vec![
        git(repo, &["status", "--porcelain", "--ignored"]),
        git(repo, &["for-each-ref"]),
        git(repo, &["worktree", "list"]),
        git(repo, &["stash", "list"]),
        hooks.join("\n"),
        std::fs::read_to_string(repo.join(".git/config")).unwrap(),
    ]
}

async fn impose_floor(url: &str, imposed: bool) {
    let floor = imposed.then_some("sandboxed");
    let (status, body) = call_as(
        url,
        reqwest::Method::PUT,
        "/ext/test/sandbox-floor",
        "alice",
        Some(json!({ "floor": floor })),
    )
    .await;
    assert_eq!(status, 200, "{body}");
}

/// Type `keys` in the terminal of `id`, as its page does.
pub(crate) async fn press(daemon: &TestDaemon, id: &str, keys: &[u8]) {
    let url = format!("ws://{}/sessions/{id}/pty", daemon.addr);
    let (mut ws, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    let size = r#"{"type":"resize","cols":100,"rows":30}"#;
    ws.send(Message::Text(size.into())).await.unwrap();
    ws.send(Message::Binary(keys.to_vec().into()))
        .await
        .unwrap();
    // Let the bridge deliver them before the socket closes.
    tokio::time::sleep(Duration::from_millis(500)).await;
}

#[tokio::test]
async fn in_the_folder_of_its_projet_it_sees_everything_and_leaves_no_trace() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    let url = daemon.url();
    let repo = repository();
    let project = project_of(&daemon, repo.path()).await;
    let before = traces(repo.path());

    // No folder named: the repository of its Projet.
    let body = json!({ "key": "k", "kind": "agent", "project": project });
    let (status, session) = open_as(&url, "alice", body).await;
    assert_eq!(status, 201, "{session}");
    assert_eq!(session["folder"], json!({ "kind": "project_repo" }));
    assert_eq!(session["cwd"], repo.path().to_str().unwrap());
    let id = session["id"].as_str().unwrap().to_string();
    let env = env_of(envs.path(), &id).await;
    assert_eq!(PathBuf::from(var(&env, "PWD")), repo.path());
    assert!(repo.path().join("draft.md").is_file());
    assert!(!tree_of(&env).starts_with(repo.path()));
    assert_eq!(traces(repo.path()), before);

    // Its Run keeps who opened it, its Projet and its configuration.
    let run_id = session["run_id"].as_str().unwrap().to_string();
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["created_by"]["id"], "alice", "{run:#}");
    assert_eq!(run["project_id"], project.as_str(), "{run:#}");
    assert_eq!(run["status"], "running", "{run:#}");

    let (status, ended) = delete_as(&url, "/ext/test/sessions/k", "alice").await;
    assert_eq!(status, 200, "{ended}");
    let (status, _) = post_as(&url, "/ext/test/sessions/k/relaunch", "alice", None).await;
    assert_eq!(status, 200);
    delete_as(&url, "/ext/test/sessions/k", "alice").await;
    assert_eq!(traces(repo.path()), before, "terminated, then relaunched");
    let (status, body) = post_as(&url, "/ext/test/sessions/k/forget", "alice", None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(traces(repo.path()), before, "forgotten");
    assert!(repo.path().join("draft.md").is_file());
    let runs = daemon.get_json("/runs?include_archived=true").await;
    assert!(!runs.to_string().contains(&run_id), "{runs:#}");
}

#[tokio::test]
async fn on_a_separate_branch_it_works_in_a_copy() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    let url = daemon.url();
    let repo = repository();
    git(repo.path(), &["branch", "release"]);
    let release = git(repo.path(), &["rev-parse", "release"]);
    let project = project_of(&daemon, repo.path()).await;
    let status_before = git(repo.path(), &["status", "--porcelain"]);

    let mut body = json!({
        "key": "k", "kind": "agent", "project": project,
        "folder": { "kind": "repository_copy", "branch": "release" }
    });
    let (status, session) = open_as(&url, "alice", body.clone()).await;
    assert_eq!(status, 201, "{session}");
    let id = session["id"].as_str().unwrap();
    let env = env_of(envs.path(), id).await;
    let tree = PathBuf::from(var(&env, "PWD"));
    assert_eq!(session["cwd"], tree.to_str().unwrap());
    assert_ne!(tree, repo.path());
    assert_eq!(git(&tree, &["rev-parse", "HEAD"]), release);
    let branch = git(&tree, &["rev-parse", "--abbrev-ref", "HEAD"]);
    assert_ne!(branch, "release", "on a branch of its own");
    assert!(!tree.join("draft.md").exists());
    assert_eq!(git(&tree, &["status", "--porcelain"]), "");
    assert_eq!(
        git(repo.path(), &["status", "--porcelain"]),
        status_before,
        "the repository of the person is as it was"
    );

    // Another repository than its Projet's is refused, with the reason.
    body["key"] = json!("other");
    body["folder"] = json!({ "kind": "repository_copy", "repository": "/nowhere" });
    let (status, refused) = open_as(&url, "alice", body).await;
    assert_eq!(status, 400, "{refused}");
    let said = refused["error"].as_str().unwrap();
    assert!(said.contains("not a member"), "{refused}");
}

#[tokio::test]
async fn without_a_projet_it_opens_at_home_or_in_an_empty_folder() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    let url = daemon.url();
    let (status, session) = open_as(&url, "alice", json!({ "key": "h", "kind": "agent" })).await;
    assert_eq!(status, 201, "{session}");
    assert_eq!(session["folder"]["kind"], "home");
    assert_eq!(session["project"], Value::Null);
    let env = env_of(envs.path(), session["id"].as_str().unwrap()).await;
    assert_eq!(PathBuf::from(var(&env, "PWD")), daemon.home());

    let empty = json!({ "key": "e", "kind": "agent", "folder": { "kind": "empty" } });
    let (status, session) = open_as(&url, "alice", empty).await;
    assert_eq!(status, 201, "{session}");
    let env = env_of(envs.path(), session["id"].as_str().unwrap()).await;
    let seen: Vec<_> = std::fs::read_dir(var(&env, "PWD"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name != ".pdo")
        .collect();
    assert!(seen.is_empty(), "{seen:?}");
}

#[tokio::test]
async fn a_shell_and_a_folder_that_is_not_there_are_refused_with_the_reason() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    let url = daemon.url();
    let home = tempfile::tempdir().unwrap();
    let (status, refused) = open_as(&url, "alice", in_path("s", "shell", home.path())).await;
    assert_eq!(status, 400, "{refused}");
    assert!(refused["error"].as_str().unwrap().contains("agent"));
    let gone = home.path().join("gone");
    let (status, refused) = open_as(&url, "alice", in_path("g", "agent", &gone)).await;
    assert_eq!(status, 400, "{refused}");
    assert!(refused["error"].as_str().unwrap().contains("no folder"));
    // Nor in a repository of its Projet that is no longer there.
    let repo = repository();
    let project = project_of(&daemon, repo.path()).await;
    drop(repo);
    for kind in ["project_repo", "repository_copy"] {
        let body = json!({
            "key": "g", "kind": "agent", "project": project, "folder": { "kind": kind }
        });
        let (status, refused) = open_as(&url, "alice", body).await;
        assert!((400..500).contains(&status), "{kind}: {status} {refused}");
        assert!(!refused["error"].as_str().unwrap().is_empty(), "{refused}");
    }
    // None left a session, nor a Run; and their keys are free.
    let (_, listed) = get_as(&url, "/ext/test/sessions", "alice").await;
    assert_eq!(listed, json!([]));
    assert_eq!(daemon.get_json("/runs").await, json!([]));
    let (status, session) = open_as(&url, "alice", in_path("g", "agent", home.path())).await;
    assert_eq!(status, 201, "{session}");
}

#[tokio::test]
async fn under_a_floor_a_path_is_refused_and_the_extension_knows_it_in_advance() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    let url = daemon.url();
    let home = tempfile::tempdir().unwrap();
    let (_, free) = get_as(&url, "/ext/test/session-folders", "alice").await;
    assert_eq!(free, json!({ "path_refused": null }));
    let (status, opened) = open_as(&url, "alice", in_path("before", "agent", home.path())).await;
    assert_eq!(status, 201, "{opened}");

    impose_floor(&url, true).await;
    let (_, told) = get_as(&url, "/ext/test/session-folders", "alice").await;
    let why = told["path_refused"].as_str().unwrap().to_string();
    assert!(why.contains("Test extension"), "{why}");
    let (status, refused) = open_as(&url, "alice", in_path("k", "agent", home.path())).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(refused["error"], why.as_str(), "the same reason");

    // One opened before goes on, and does not come back in its folder.
    let (_, before) = get_as(&url, "/ext/test/sessions/before", "alice").await;
    assert_eq!(before["state"], "running", "{before}");
    delete_as(&url, "/ext/test/sessions/before", "alice").await;
    let path = "/ext/test/sessions/before/relaunch";
    let (status, refused) = post_as(&url, path, "alice", None).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(refused["error"], why.as_str(), "{refused}");
    impose_floor(&url, false).await;
    let (status, back) = post_as(&url, path, "alice", None).await;
    assert_eq!(status, 200, "{back}");
}

#[tokio::test]
async fn a_question_in_the_dialog_of_its_harness_waits_a_choice_lifts_it_escape_keeps_it() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let url = daemon.url();
    let home = tempfile::tempdir().unwrap();
    let (status, session) = open_as(&url, "alice", in_path("q", "agent", home.path())).await;
    assert_eq!(status, 201, "{session}");
    let id = session["id"].as_str().unwrap().to_string();
    let session = session_when(&url, "q", |s| s["state"] == "running").await;
    assert_eq!(session["question_hooks"], true, "{session}");

    // The hooks are armed, in the folder of its Run: at its launch and at each
    // relaunch.
    let armed = |env: &str| {
        let settings = tree_of(env).join(".pdo/prompts/__session__-iter-1.settings.json");
        let text = std::fs::read_to_string(&settings)
            .unwrap_or_else(|e| panic!("{}: {e}", settings.display()));
        assert!(text.contains("pdo wait-user --hook"), "{text}");
        assert!(text.contains("pdo wait-user --lift"), "{text}");
        settings
    };
    let env = env_of(envs.path(), &id).await;
    std::fs::remove_file(armed(&env)).unwrap();

    // What the hook before the question runs.
    let hook = ["wait-user", "--hook"];
    let (code, said) = pdo_in_session(&daemon, &id, &hook, QUESTION).await;
    assert_eq!(code, Some(0), "{said}");
    let waiting = session_when(&url, "q", |s| s["state"] == "awaiting_user").await;
    assert_eq!(waiting["wait_message"], "Which database?");

    // An arrow key is no answer yet; the choice made, the hook after lifts it.
    press(&daemon, &id, b"\x1b[B").await;
    let (_, still) = get_as(&url, "/ext/test/sessions/q", "alice").await;
    assert_eq!(still["state"], "awaiting_user", "{still}");
    let lift = ["wait-user", "--lift"];
    let (code, said) = pdo_in_session(&daemon, &id, &lift, "{}").await;
    assert_eq!(code, Some(0), "{said}");
    let (_, lifted) = get_as(&url, "/ext/test/sessions/q", "alice").await;
    assert_eq!(lifted["state"], "running", "{lifted}");
    assert!(lifted.get("wait_message").is_none(), "{lifted}");
    let changes = |state: &str| {
        let events = control.events();
        let of = |e: &&Value| {
            e["type"] == "hosted_session_changed"
                && e["session"]["id"] == id.as_str()
                && e["session"]["state"] == state
        };
        events.iter().filter(of).count()
    };
    assert!(changes("awaiting_user") >= 1 && changes("running") >= 2);

    // Nothing to lift: nothing happens.
    let (_, before) = get_as(&url, &format!("/sessions/{id}/events"), "alice").await;
    let (code, said) = pdo_in_session(&daemon, &id, &lift, "{}").await;
    assert_eq!(code, Some(0), "{said}");
    let (status, said) = post_as(
        &url,
        &format!("/sessions/{id}/wait-user/lift"),
        "alice",
        None,
    )
    .await;
    assert_eq!(status, 200, "{said}");
    let (_, after) = get_as(&url, &format!("/sessions/{id}/events"), "alice").await;
    assert_eq!(before, after);

    // Escape: no hook runs after the question, it still waits.
    pdo_in_session(&daemon, &id, &hook, QUESTION).await;
    session_when(&url, "q", |s| s["state"] == "awaiting_user").await;
    press(&daemon, &id, b"\x1b").await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let (_, still) = get_as(&url, "/ext/test/sessions/q", "alice").await;
    assert_eq!(still["state"], "awaiting_user", "{still}");
    assert_eq!(still["wait_message"], "Which database?");

    delete_as(&url, "/ext/test/sessions/q", "alice").await;
    let (code, _) = pdo_in_session(&daemon, &id, &lift, "{}").await;
    assert_eq!(code, Some(0), "ended, there is nothing to lift");
    std::fs::remove_file(envs.path().join(format!("{id}.env"))).unwrap();
    let (status, back) = post_as(&url, "/ext/test/sessions/q/relaunch", "alice", None).await;
    assert_eq!(status, 200, "{back}");
    assert_eq!(back["question_hooks"], true, "{back}");
    armed(&env_of(envs.path(), &id).await);
}

#[tokio::test]
async fn its_run_never_completes_and_takes_no_gesture_of_a_run() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let url = daemon.url();
    let home = tempfile::tempdir().unwrap();
    let (_, session) = open_as(&url, "alice", in_path("k", "agent", home.path())).await;
    let run_id = session["run_id"].as_str().unwrap().to_string();
    let node = format!("/runs/{run_id}/nodes/__session__");
    for (path, body) in [
        (format!("{node}/complete?iter=1"), json!({})),
        (format!("{node}/fail?iter=1"), json!({ "reason": "x" })),
        (format!("{node}/skip?iter=1"), json!({ "reason": "x" })),
        (format!("{node}/stop"), json!({})),
        (format!("{node}/retry"), json!({})),
        (
            format!("/runs/{run_id}/commands"),
            json!({ "kind": "cancel_run" }),
        ),
        (
            format!("/runs/{run_id}/commands"),
            json!({ "kind": "pause_run" }),
        ),
        (
            format!("/runs/{run_id}/commands"),
            json!({ "kind": "cleanup_run" }),
        ),
    ] {
        let (status, refused) = post_as(&url, &path, "alice", Some(body.clone())).await;
        assert!(
            (400..500).contains(&status),
            "{path} {body}: {status} {refused}"
        );
    }
    let (_, still) = get_as(&url, "/ext/test/sessions/k", "alice").await;
    assert_eq!(still["state"], "running", "{still}");
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "running", "{run:#}");

    // Reading its Run is reading the session.
    control.set(Refusal::parse("session:read~bob").unwrap());
    for path in [format!("/runs/{run_id}"), format!("/runs/{run_id}/events")] {
        let (status, body) = get_as(&url, &path, "bob").await;
        assert_eq!(status, 403, "{path}: {body}");
        let (status, body) = get_as(&url, &path, "alice").await;
        assert_eq!(status, 200, "{path}: {body}");
    }
    let (_, seen) = get_as(&url, "/runs", "bob").await;
    assert!(!seen.to_string().contains(&run_id), "{seen:#}");
}

/// Its process gone by itself, the session is ended, its Run with it, and it
/// is relaunched.
#[tokio::test]
async fn its_agent_gone_it_ends_and_relaunches() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    let url = daemon.url();
    let home = tempfile::tempdir().unwrap();
    let (_, session) = open_as(&url, "alice", in_path("x", "agent", home.path())).await;
    let id = session["id"].as_str().unwrap().to_string();
    env_of(envs.path(), &id).await;
    press(&daemon, &id, b"exit\r").await;
    let ended = session_when(&url, "x", |s| s["state"] == "ended").await;
    assert_eq!(ended["end_reason"], "exited", "{ended}");
    let run_id = session["run_id"].as_str().unwrap();
    // Recorded in turn: its Run ends right after its agent.
    let limit = Duration::from_secs(10);
    wait_for(&daemon, run_id, "its Run to end", limit, |run| {
        run["status"] == "halted"
    })
    .await;
    let (status, back) = post_as(&url, "/ext/test/sessions/x/relaunch", "bob", None).await;
    assert_eq!(status, 200, "{back}");
    assert_eq!(back["state"], "running", "{back}");
    assert_eq!(back["started_by"]["id"], "bob", "{back}");
}
