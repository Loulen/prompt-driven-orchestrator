//! The sessions of the extensions on a Runner an extension provides, under an
//! imposed Sandbox floor, against the real daemon and a real `pdo runner`:
//!
//! - on a repository of its Projet, it works in a copy there; without one, in
//!   an empty folder; a path of the daemon's machine is refused with its
//!   reason;
//! - its terminal, its journal, its live artifacts and its questions work as
//!   on the daemon's machine;
//! - it waits for a place with the reason, is refused with the provider's, and
//!   does not go to a Runner whose `pdo` is too old;
//! - relaunched, it resumes its conversation, on another Runner when its own
//!   was lost.

use std::path::{Path, PathBuf};
use std::time::Duration;

use pdo::extension_api::AssignmentRefusal;
use serde_json::{json, Value};

use crate::common::flow::git;
use crate::hosted_sessions::{delete_as, get_as, in_path, open_as, post_as, session_when};
use crate::provided_runner::{agent_fixture_with, run_state, Fixture};
use crate::provided_runner_no_repository::project;
use crate::provided_runner_resume_point::{project_dir, until, RUNNER_B};
use crate::session_runs::{press, QUESTION};
use crate::test_extension::runners::{Answer, RunnerSetup, REFUSAL_CODE, RUNNER};

/// The agent says where it works in a live artifact.
pub(crate) const SAYS_WHERE: &str = "mkdir -p \"$PDO_LIVE_DIR\"; \
     { pwd; if [ -e .git ]; then git rev-parse HEAD; else echo none; fi; ls; } > \"$PDO_LIVE_DIR/where.md\"";

/// It answers as a shell.
pub(crate) const SHELL: &str = "PS1='$ ' exec bash --norc --noprofile -i";

/// A daemon under the floor, its Runs on the Runners of the test extension.
pub(crate) async fn under_a_floor(tweak: impl FnOnce(&mut RunnerSetup)) -> Fixture {
    let f = agent_fixture_with(|setup| {
        setup.tmux_cmd = Some(format!("{SAYS_WHERE}; {SHELL}"));
        setup.completion_wait_ms = 1_500;
        tweak(setup);
    })
    .await;
    let resp = reqwest::Client::new()
        .put(format!("{}/ext/test/sandbox-floor", f.daemon.url()))
        .json(&json!({ "floor": "sandboxed" }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    f
}

/// Open `key` in `folder`, in `project`: the session once it runs.
pub(crate) async fn opened(f: &Fixture, key: &str, folder: Value, project: Option<&str>) -> Value {
    let body = json!({ "key": key, "kind": "agent", "folder": folder, "project": project });
    let (status, session) = open_as(&f.daemon.url(), "alice", body).await;
    assert_eq!(status, 201, "{session}");
    session_when(&f.daemon.url(), key, |s| s["state"] == "running").await
}

/// The live artifact `path` of the session `key`, once it reads.
pub(crate) async fn live(f: &Fixture, key: &str, path: &str) -> String {
    let url = format!("{}/ext/test/sessions/{key}/live/{path}", f.daemon.url());
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        let read = reqwest::get(&url).await.unwrap();
        let (status, text) = (read.status(), read.text().await.unwrap());
        if status == 200 && text.lines().count() >= 2 {
            return text;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{path}: {status} {text}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Where the agent says it works, on its Runner.
pub(crate) fn folder_of(said: &str) -> PathBuf {
    PathBuf::from(said.lines().next().unwrap())
}

#[tokio::test]
async fn on_a_repository_it_works_in_a_copy_on_the_runner_and_a_path_is_refused() {
    let f = under_a_floor(|_| {}).await;
    let url = f.daemon.url();
    let project = project(&f.daemon).await;
    let on_the_runner = f.daemon.repo_root().join("runner-root");
    let head = git(Path::new(&f.daemon.target_repo()), &["rev-parse", "HEAD"]);

    // As an extension of the previous version asks for it.
    let asked = json!({ "kind": "project_repo" });
    let session = opened(&f, "repo", asked.clone(), Some(&project)).await;
    assert_eq!(session["folder"], asked, "as it was asked for");
    let run = run_state(&f.daemon, session["run_id"].as_str().unwrap()).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    let said = live(&f, "repo", "where.md").await;
    assert!(folder_of(&said).starts_with(&on_the_runner), "{said}");
    assert!(said.contains(&head), "a copy of the repository: {said}");
    assert!(!said.contains("none"), "{said}");
    let request = &f.control.runners.requests()[0];
    assert!(request.session, "{request:?}");

    let empty = opened(&f, "empty", json!({ "kind": "empty" }), None).await;
    assert_eq!(empty["project"], Value::Null);
    let said = live(&f, "empty", "where.md").await;
    let folder = folder_of(&said);
    assert!(folder.starts_with(&on_the_runner), "{said}");
    assert_eq!(said.lines().nth(1), Some("none"), "no repository: {said}");
    assert_eq!(said.lines().count(), 2, "nothing in it: {said}");

    let (_, told) = get_as(&url, "/ext/test/session-folders", "alice").await;
    let why = told["path_refused"].as_str().unwrap();
    let (status, refused) = open_as(
        &url,
        "alice",
        in_path("path", "agent", f.daemon.repo_root()),
    )
    .await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(refused["error"], why);
    assert_eq!(f.control.runners.requests().len(), 2, "no Run was made");
}

#[tokio::test]
async fn its_terminal_its_question_and_its_journal_work_on_the_runner() {
    let f = under_a_floor(|_| {}).await;
    let url = f.daemon.url();
    let session = opened(&f, "k", json!({ "kind": "empty" }), None).await;
    assert_eq!(session["question_hooks"], true, "{session}");
    let id = session["id"].as_str().unwrap().to_string();
    let folder = folder_of(&live(&f, "k", "where.md").await);

    // What is typed in its page reaches it, its hooks reach the daemon.
    std::fs::write(folder.join("question.json"), QUESTION).unwrap();
    // It waits for the choice by itself: no key of a person lifts the wait.
    let hooks = b"pdo wait-user --hook < question.json; \
        while [ ! -e answered ]; do sleep 0.1; done; pdo wait-user --lift < /dev/null\r";
    press(&f.daemon, &id, hooks).await;
    let waiting = session_when(&url, "k", |s| s["state"] == "awaiting_user").await;
    assert_eq!(waiting["wait_message"], "Which database?");
    press(&f.daemon, &id, b"\x1b").await;
    let (_, still) = get_as(&url, "/ext/test/sessions/k", "alice").await;
    assert_eq!(still["state"], "awaiting_user", "{still}");
    // The hook after the question, once the choice is made in the dialog.
    std::fs::write(folder.join("answered"), "").unwrap();
    session_when(&url, "k", |s| s["state"] == "running").await;

    press(&f.daemon, &id, b"pdo complete; echo said-$? > said.txt\r").await;
    let said = folder.join("said.txt");
    until(
        "its `pdo complete` to answer",
        Duration::from_secs(20),
        || std::fs::read_to_string(&said).is_ok_and(|t| t == "said-3\n"),
    )
    .await;
    let (status, ended) = delete_as(&url, "/ext/test/sessions/k", "alice").await;
    assert_eq!(status, 200, "{ended}");
    assert_eq!(ended["end_reason"], "terminated", "{ended}");
    let (_, events) = get_as(&url, &format!("/sessions/{id}/events"), "alice").await;
    let kinds: Vec<_> = events
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "opened",
            "running",
            "awaiting_user",
            "resumed",
            "terminated"
        ]
    );
}

#[tokio::test]
async fn it_waits_for_a_place_with_the_reason_of_the_provider_or_is_refused_with_it() {
    let f = under_a_floor(|_| {}).await;
    let url = f.daemon.url();
    f.control.runners.answer(Answer::Wait);
    let resp = reqwest::Client::new()
        .put(format!("{url}/ext/test/runners/wait-reason"))
        .json(&json!({ "reason": "Every Runner is full." }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let empty = json!({ "key": "k", "kind": "agent", "folder": { "kind": "empty" } });
    let (status, session) = open_as(&url, "alice", empty.clone()).await;
    assert_eq!(status, 201, "{session}");
    assert_eq!(session["state"], "starting", "{session}");
    let waiting = session_when(&url, "k", |s| s["waiting"].is_object()).await;
    assert_eq!(waiting["waiting"]["reason"], "Every Runner is full.");
    f.control.runners.answer(Answer::Runner);
    f.control.runners.place_freed();
    let started = session_when(&url, "k", |s| s["state"] == "running").await;
    assert!(started.get("waiting").is_none(), "{started}");

    f.control
        .runners
        .answer(Answer::Refuse(AssignmentRefusal::new(
            REFUSAL_CODE,
            "Nobody here may open a session.",
        )));
    let mut other = empty;
    other["key"] = json!("other");
    let (status, refused) = open_as(&url, "alice", other).await;
    assert_eq!(status, 409, "{refused}");
    let said = refused["error"].as_str().unwrap();
    assert!(said.contains("Nobody here may open a session."), "{said}");
    let (status, _) = get_as(&url, "/ext/test/sessions/other", "alice").await;
    assert_eq!(status, 404, "it left nothing");
}

#[tokio::test]
async fn a_runner_too_old_for_a_session_is_not_chosen() {
    let f = under_a_floor(|setup| {
        setup.says_revision = Some(12);
        setup.fit = Some(RUNNER_B.to_string());
    })
    .await;
    let session = opened(&f, "k", json!({ "kind": "empty" }), None).await;
    let run = run_state(&f.daemon, session["run_id"].as_str().unwrap()).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let last = f.control.runners.requests().pop().unwrap();
    assert!(last.unfit[0].why.contains("too old"), "{last:?}");
}

/// Its conversation where its harness wrote it on the Runner, for `folder`.
pub(crate) async fn conversation(f: &Fixture, run_id: &str, folder: &Path) -> PathBuf {
    let sid = f.daemon.pinned_session_id(run_id, "__session__").await;
    project_dir(f, folder).join(format!("{sid}.jsonl"))
}

/// Its conversation holds a code word on its Runner, in `folder`, and the
/// daemon keeps it.
pub(crate) async fn speaks(f: &Fixture, run_id: &str, folder: &Path) -> PathBuf {
    let spoken = conversation(f, run_id, folder).await;
    std::fs::create_dir_all(spoken.parent().unwrap()).unwrap();
    std::fs::write(
        &spoken,
        "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"AUBERGINE\"}}\n",
    )
    .unwrap();
    let name = spoken.file_name().unwrap().to_owned();
    // In its Run on the daemon's side: under the repository, or the home folder.
    let root = f.daemon.repo_root();
    until("the daemon to keep it", Duration::from_secs(20), || {
        let found = std::process::Command::new("find")
            .arg(root)
            .args(["-path", "*/runner-*", "-prune", "-o", "-name"])
            .arg(&name)
            .arg("-print")
            .output()
            .unwrap();
        !found.stdout.is_empty()
    })
    .await;
    spoken
}

#[tokio::test]
async fn relaunched_it_resumes_its_conversation_even_once_its_runner_is_lost() {
    let f = under_a_floor(|setup| setup.relaunch_to = Some(RUNNER_B.to_string())).await;
    let url = f.daemon.url();
    let session = opened(&f, "k", json!({ "kind": "empty" }), None).await;
    let run_id = session["run_id"].as_str().unwrap().to_string();
    let folder = folder_of(&live(&f, "k", "where.md").await);
    let spoken = speaks(&f, &run_id, &folder).await;
    let name = spoken.file_name().unwrap().to_owned();
    delete_as(&url, "/ext/test/sessions/k", "alice").await;
    let (status, back) = post_as(&url, "/ext/test/sessions/k/relaunch", "alice", None).await;
    assert_eq!(status, 200, "{back}");
    // Its last turn is over: it waits for a person.
    session_when(&url, "k", |s| s["state"] == "awaiting_user").await;
    assert_eq!(conversation(&f, &run_id, &folder).await, spoken, "resumed");

    f.control.runners.kill(RUNNER);
    let lost = session_when(&url, "k", |s| s["state"] == "ended").await;
    assert_eq!(lost["end_reason"], "exited", "{lost}");
    let (status, back) = post_as(&url, "/ext/test/sessions/k/relaunch", "alice", None).await;
    assert_eq!(status, 200, "{back}");
    // Its last turn is over: it waits for a person.
    session_when(&url, "k", |s| s["state"] == "awaiting_user").await;
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let on_b = run["runner_workspace"].as_str().unwrap();
    let there = conversation(&f, &run_id, &Path::new(on_b).join("work")).await;
    assert_eq!(there.file_name(), Some(name.as_os_str()), "the same one");
    let text = std::fs::read_to_string(&there).unwrap();
    assert!(text.contains("AUBERGINE"), "{text}");
}
