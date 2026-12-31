//! The Mise de côté of the sessions of the extensions, on Runners an extension
//! provides, against the real daemon and a real `pdo runner`:
//!
//! - a finished turn waits for a person, without the agent saying so; at work,
//!   a session is never set aside;
//! - its turn over before the daemon saw a dialog of its harness answered, it
//!   waits all the same;
//! - its background work open, its turn end waits for nobody, however late the
//!   daemon's mirror of its transcript is;
//! - set aside, its place is given back, and its extension reads it in its
//!   state, its events and its journal;
//! - its answer is kept while every Runner is full, then it resumes on another
//!   one with its conversation, its uncommitted file and the answer; resumed
//!   without one, it waits again; the Runner it left keeps no copy of it;
//! - ended set aside, its uncommitted work waits for its relaunch, or goes with
//!   its archive;
//! - without a repository, its agent is told its folder is empty;
//! - a restart of the daemon reads it back set aside;
//! - a harness that does not resume by identity, the embedded Runner and a
//!   refused Garde de pilotage leave it where it is, with the reason.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::hosted_sessions::{delete_as, get_as, in_path, open_as, post_as, session_when};
use crate::provided_runner::{run_state, runner_worktree, seed, Fixture, AGENT_YAML};
use crate::provided_runner_background_work::append;
use crate::provided_runner_no_repository::project;
use crate::provided_runner_resume_point::{hidden_ref_named, until, RUNNER_B};
use crate::provided_runner_set_aside::daemon_at;
use crate::session_runs::press;
use crate::session_runs_on_runner::{
    conversation, folder_of, live, opened, speaks, under_a_floor, SAYS_WHERE, SHELL,
};
use crate::test_extension::runners::{Answer, RUNNER, RUNNER_NAME};
use crate::test_extension::Refusal;

const K: &str = "/ext/test/sessions/k";

/// The turn of the agent of the session `k` ends, as the hook of its harness
/// tells it: it waits for a person.
async fn ends_its_turn(f: &Fixture, session: &Value) -> Value {
    let id = session["id"].as_str().unwrap();
    press(&f.daemon, id, b"pdo wait-user --turn-ended\r").await;
    session_when(&f.daemon.url(), "k", |s| s["state"] == "awaiting_user").await
}

/// `POST /runs/{run_id}/set-aside` for `actor`.
async fn set_aside(f: &Fixture, session: &Value, actor: &str) -> (u16, Value) {
    let path = format!("/runs/{}/set-aside", session["run_id"].as_str().unwrap());
    post_as(&f.daemon.url(), &path, actor, Some(json!({}))).await
}

/// The session `k` set aside: as its extension reads it.
async fn is_set_aside(f: &Fixture, session: &Value) -> Value {
    let (status, body) = set_aside(f, session, "alice").await;
    assert_eq!(status, 200, "{body}");
    let (_, aside) = get_as(&f.daemon.url(), K, "alice").await;
    assert_eq!(aside["state"], "awaiting_user", "{aside:#}");
    assert_eq!(aside["set_aside"]["phase"], "set_aside", "{aside:#}");
    assert_eq!(aside["set_aside"]["runner_name"], RUNNER_NAME, "{aside:#}");
    aside
}

/// The session `k` back from its Mise de côté, on the Runner `on`.
async fn is_back(f: &Fixture, session: &Value, on: &str) -> Value {
    let back = session_when(&f.daemon.url(), "k", |s| s.get("set_aside").is_none()).await;
    assert_ne!(back["state"], "ended", "{back:#}");
    let run = run_state(&f.daemon, session["run_id"].as_str().unwrap()).await;
    assert_eq!(run["runner"], on, "{run:#}");
    back
}

/// What its agent read first, in the file `name` of its Run on its Runner.
async fn read_first(f: &Fixture, session: &Value, name: &str) -> String {
    let run_id = session["run_id"].as_str().unwrap();
    let mut tree = runner_worktree(&f.daemon, run_id).await;
    if !tree.is_dir() {
        // A Run without a repository has its folder alone there.
        let run = run_state(&f.daemon, run_id).await;
        tree = Path::new(run["runner_workspace"].as_str().unwrap()).join("work");
    }
    let path = tree.join(".pdo/prompts").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// What its agent read first where it resumed.
async fn first_message(f: &Fixture, session: &Value) -> String {
    read_first(f, session, "__session__-iter-1.resume.md").await
}

/// Where the agent says it works, once it is not `before`.
async fn elsewhere_than(f: &Fixture, before: &Path) -> PathBuf {
    for _ in 0..200 {
        let folder = folder_of(&live(f, "k", "where.md").await);
        if folder != before {
            return folder;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("it still works in {}", before.display());
}

/// The Runner the session left is told that it runs elsewhere, while it still
/// runs: the copy `folder` is gone from there.
async fn no_copy_left_in(folder: &Path) {
    until("the copy left behind", Duration::from_secs(30), || {
        !folder.exists()
    })
    .await;
}

/// The session `k` in a copy of the repository of its Projet on [`RUNNER`],
/// its conversation kept by the daemon; and the folder it works in.
async fn in_a_copy(f: &Fixture) -> (Value, PathBuf) {
    let project = project(&f.daemon).await;
    let folder = json!({ "kind": "repository_copy" });
    let session = opened(f, "k", folder, Some(&project)).await;
    let folder = folder_of(&live(f, "k", "where.md").await);
    speaks(f, session["run_id"].as_str().unwrap(), &folder).await;
    (session, folder)
}

#[tokio::test]
async fn answered_while_every_runner_is_full_it_resumes_elsewhere_with_its_work_and_the_answer() {
    let f = under_a_floor(|setup| setup.resume_to = Some(RUNNER_B.to_string())).await;
    let url = f.daemon.url();
    let (session, folder) = in_a_copy(&f).await;
    let run_id = session["run_id"].as_str().unwrap();
    std::fs::write(folder.join("untracked.txt"), "in progress\n").unwrap();
    let conversation_id = f.daemon.pinned_session_id(run_id, "__session__").await;

    // At work, never.
    let (status, refused) = set_aside(&f, &session, "alice").await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(refused["error"], "node_working", "{refused}");
    let said = refused["message"].as_str().unwrap();
    assert!(said.contains("the agent of the session"), "{said}");

    let waiting = ends_its_turn(&f, &session).await;
    assert!(
        waiting.get("wait_message").is_none(),
        "it said nothing: {waiting}"
    );
    is_set_aside(&f, &session).await;
    let run = run_state(&f.daemon, run_id).await;
    assert!(run["runner"].is_null(), "{run:#}");
    assert!(f.control.runners.forgotten().contains(&run_id.to_string()));
    let told = f.control.events().into_iter().any(|e| {
        e["type"] == "hosted_session_changed"
            && e["session"]["key"] == "k"
            && e["session"]["set_aside"]["phase"] == "set_aside"
    });
    assert!(told, "its extension is told");
    // Its stopped session is no dead one, and nothing is typed in it.
    f.daemon.run_stale_detection_tick().await;
    let body = Some(json!({ "text": "blue" }));
    let (status, refused) = post_as(&url, &format!("{K}/type"), "alice", body).await;
    assert_eq!(status, 409, "{refused}");

    f.control.runners.answer(Answer::Wait);
    let answer = Some(json!({ "answer": "blue, please" }));
    let (status, kept) = post_as(&url, &format!("{K}/resume"), "alice", answer).await;
    assert_eq!(status, 200, "{kept}");
    assert_eq!(kept["set_aside"]["phase"], "waiting", "{kept:#}");
    assert_eq!(kept["set_aside"]["answered"], true, "{kept:#}");
    assert!(kept["waiting"]["reason"].is_string(), "{kept:#}");
    assert!(!kept["set_aside"].to_string().contains("blue"), "{kept:#}");
    let last = f.control.runners.requests().pop().unwrap();
    assert!(last.session, "{last:?}");
    let previous = last.previous_runner.as_ref().map(|r| r.as_str());
    assert_eq!(previous, Some(RUNNER));

    f.control.runners.answer(Answer::Runner);
    f.control.runners.place_freed();
    is_back(&f, &session, RUNNER_B).await;
    let there = elsewhere_than(&f, &folder).await;
    let work = std::fs::read_to_string(there.join("untracked.txt")).unwrap();
    assert_eq!(work, "in progress\n");
    no_copy_left_in(&folder).await;
    let spoken = conversation(&f, run_id, &there).await;
    assert!(spoken.to_string_lossy().contains(&conversation_id));
    let spoken = std::fs::read_to_string(&spoken).unwrap();
    assert!(spoken.contains("AUBERGINE"), "{spoken}");
    let read = first_message(&f, &session).await;
    assert!(read.contains("set this session aside"), "{read}");
    assert!(read.ends_with("[pdo-answer]\nblue, please"), "{read}");

    let path = format!("/sessions/{}/events", session["id"].as_str().unwrap());
    let (_, journal) = get_as(&url, &path, "alice").await;
    let kinds: Vec<_> = journal
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds[..5],
        ["opened", "running", "awaiting_user", "set_aside", "resumed"]
    );
}

/// The person answers « Trust this repository? » and the turn is over while the
/// daemon still reads the dialog on the screen: the wait on it gives way to the
/// turn end, which the answered dialog does not lift.
#[tokio::test]
async fn its_turn_over_before_its_answered_dialog_is_seen_it_waits_and_is_set_aside() {
    const DIALOG: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../pdo-harness/tests/fixtures/dialogs/claude-2.1.358-trust-repository.txt"
    );
    let f = under_a_floor(|setup| {
        setup.tmux_cmd = Some(format!(
            "{SAYS_WHERE}; cat '{DIALOG}'; read -r answer; pdo wait-user --turn-ended; \
             for i in $(seq 1 60); do echo \"working $i\"; done; {SHELL}"
        ));
    })
    .await;
    let session = opened(&f, "k", json!({ "kind": "empty" }), None).await;
    let run_id = session["run_id"].as_str().unwrap();
    let folder = folder_of(&live(&f, "k", "where.md").await);
    speaks(&f, run_id, &folder).await;
    let asked = session_when(&f.daemon.url(), "k", |s| s["state"] == "awaiting_user").await;
    let said = asked["wait_message"].as_str().unwrap_or_default();
    assert!(said.starts_with("Trust this repository?"), "{asked:#}");

    // Enter alone, as in the dialog: no typed answer lifts the wait.
    press(&f.daemon, session["id"].as_str().unwrap(), b"\r").await;
    session_when(&f.daemon.url(), "k", |s| {
        s["state"] == "awaiting_user" && s.get("wait_message").is_none()
    })
    .await;
    // The watch reads the screen again, twice: the dialog is gone from it.
    tokio::time::sleep(pdo_run::application::harness_dialog::DIALOG_TICK * 3).await;
    let run = run_state(&f.daemon, run_id).await;
    let awaiting = &run["nodes"]["__session__"]["awaiting"];
    assert_eq!(awaiting["cause"], "turn_ended", "{run:#}");
    is_set_aside(&f, &session).await;
}

/// The command an agent left running is work: its turn end carries what its
/// transcript gained, so the daemon knows of it before any beat of the Runner.
#[tokio::test]
async fn its_background_work_open_it_does_not_wait_and_is_not_set_aside() {
    const LAUNCHED: &str =
        include_str!("../../pdo-harness/tests/fixtures/background_work/bash_launched.jsonl");
    const COMPLETED: &str =
        include_str!("../../pdo-harness/tests/fixtures/background_work/bash_completed.jsonl");
    const TURN_ENDED: &str =
        include_str!("../../pdo-harness/tests/fixtures/turn_state/turn_ended.jsonl");

    // No beat during the test: only a turn end carries the transcript.
    let f = under_a_floor(|setup| setup.transcript_ms = 600_000).await;
    let session = opened(&f, "k", json!({ "kind": "empty" }), None).await;
    let (id, run_id) = (&session["id"], session["run_id"].as_str().unwrap());
    let folder = folder_of(&live(&f, "k", "where.md").await);
    let transcript = conversation(&f, run_id, &folder).await;
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();

    append(&transcript, &format!("{LAUNCHED}{TURN_ENDED}"));
    let ends = b"pdo wait-user --turn-ended; touch turn.done\r";
    press(&f.daemon, id.as_str().unwrap(), ends).await;
    until("the turn end relayed", Duration::from_secs(30), || {
        folder.join("turn.done").exists()
    })
    .await;
    let (_, at_work) = get_as(&f.daemon.url(), K, "alice").await;
    assert_eq!(at_work["state"], "running", "{at_work:#}");
    let events = f.daemon.get_json(&format!("/runs/{run_id}/events")).await;
    assert!(!events.to_string().contains("node_awaiting_user"));
    let (status, refused) = set_aside(&f, &session, "alice").await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(refused["error"], "node_working", "{refused}");

    // Its end woke the agent, which handed back: now it waits.
    append(&transcript, &format!("{COMPLETED}{TURN_ENDED}"));
    ends_its_turn(&f, &session).await;
    is_set_aside(&f, &session).await;
}

#[tokio::test]
async fn resumed_without_an_answer_it_waits_again_and_ended_set_aside_it_relaunches() {
    let f = under_a_floor(|_| {}).await;
    let url = f.daemon.url();
    let (session, folder) = in_a_copy(&f).await;
    let run_id = session["run_id"].as_str().unwrap();
    ends_its_turn(&f, &session).await;
    is_set_aside(&f, &session).await;

    let path = format!("/runs/{run_id}/commands");
    let resume = Some(json!({ "kind": "resume_run" }));
    let (status, body) = post_as(&url, &path, "alice", resume).await;
    assert_eq!(status, 200, "{body}");
    is_back(&f, &session, RUNNER).await;
    session_when(&url, "k", |s| s["state"] == "awaiting_user").await;
    let read = first_message(&f, &session).await;
    assert!(read.contains("Nobody answered yet"), "{read}");
    assert!(!read.contains("[pdo-answer]"), "{read}");

    // Not set aside any more: there is nothing to resume.
    let (status, refused) = post_as(&url, &format!("{K}/resume"), "alice", None).await;
    assert_eq!(status, 409, "{refused}");

    is_set_aside(&f, &session).await;
    let (status, ended) = delete_as(&url, K, "alice").await;
    assert_eq!(status, 200, "{ended}");
    assert_eq!(ended["end_reason"], "terminated", "{ended:#}");
    assert!(ended.get("set_aside").is_none(), "{ended:#}");
    let (status, back) = post_as(&url, &format!("{K}/relaunch"), "alice", None).await;
    assert_eq!(status, 200, "{back}");
    session_when(&url, "k", |s| s["state"] == "awaiting_user").await;
    let run = run_state(&f.daemon, run_id).await;
    assert_eq!(run["runner"], RUNNER, "it has a place again: {run:#}");
    assert_eq!(folder_of(&live(&f, "k", "where.md").await), folder);
}

/// The Point de reprise of the session of `run_id` on its remote, if any.
fn resume_point(f: &Fixture, run_id: &str) -> Option<String> {
    hidden_ref_named(&f.daemon, &format!("refs/pdo/runs/{run_id}/*"))
}

/// Ended while set aside, then relaunched, where its provider prefers: its
/// uncommitted work comes back with it, on the Runner that kept its copy as on
/// another one, which leaves none behind. Ended again, nothing of it stays on
/// its remote.
#[tokio::test]
async fn ended_set_aside_then_relaunched_it_has_its_uncommitted_work() {
    for on in [RUNNER, RUNNER_B] {
        let f = under_a_floor(|setup| setup.resume_to = Some(on.to_string())).await;
        let url = f.daemon.url();
        let (session, folder) = in_a_copy(&f).await;
        let run_id = session["run_id"].as_str().unwrap();
        std::fs::write(folder.join("untracked.txt"), "in progress\n").unwrap();
        ends_its_turn(&f, &session).await;
        is_set_aside(&f, &session).await;
        let (status, ended) = delete_as(&url, K, "alice").await;
        assert_eq!(status, 200, "{ended}");
        assert!(folder.is_dir(), "kept for a relaunch there");
        // What its end deletes is deleted apart, on a thread of its own.
        tokio::time::sleep(Duration::from_secs(1)).await;
        let kept = resume_point(&f, run_id);
        assert!(kept.is_some(), "its Point de reprise outlives its end");

        let (status, back) = post_as(&url, &format!("{K}/relaunch"), "alice", None).await;
        assert_eq!(status, 200, "{back}");
        let run = run_state(&f.daemon, run_id).await;
        assert_eq!(run["runner"], on, "{run:#}");
        let there = match on {
            RUNNER => folder_of(&live(&f, "k", "where.md").await),
            _ => {
                no_copy_left_in(&folder).await;
                elsewhere_than(&f, &folder).await
            }
        };
        let work = std::fs::read_to_string(there.join("untracked.txt"));
        assert_eq!(work.ok().as_deref(), Some("in progress\n"), "on {on}");

        let (status, ended) = delete_as(&url, K, "alice").await;
        assert_eq!(status, 200, "{ended}");
        until("its Point de reprise", Duration::from_secs(30), || {
            resume_point(&f, run_id).is_none()
        })
        .await;
    }
}

/// Ended while set aside and never relaunched: its Point de reprise goes with
/// it once it is archived, which names first the uncommitted work it loses.
#[tokio::test]
async fn ended_set_aside_then_archived_it_leaves_no_resume_point() {
    let f = under_a_floor(|_| {}).await;
    let (session, folder) = in_a_copy(&f).await;
    let run_id = session["run_id"].as_str().unwrap();
    std::fs::write(folder.join("untracked.txt"), "in progress\n").unwrap();
    ends_its_turn(&f, &session).await;
    is_set_aside(&f, &session).await;
    let url = f.daemon.url();
    let (status, ended) = delete_as(&url, K, "alice").await;
    assert_eq!(status, 200, "{ended}");
    assert!(resume_point(&f, run_id).is_some());

    let path = format!("/runs/{run_id}/commands");
    // Only what says it loses that file archives it.
    let archive = Some(json!({ "kind": "cleanup_run" }));
    let (status, refusal) = post_as(&url, &path, "alice", archive).await;
    assert_eq!(status, 409, "{refusal}");
    let lost = &refusal["runs"][0]["repos"][0];
    assert_eq!(lost["reason"], "set_aside", "{refusal:#}");
    assert_eq!(lost["files"], json!(["worktree/untracked.txt"]));
    assert!(resume_point(&f, run_id).is_some());
    let archive = Some(json!({ "kind": "cleanup_run", "force": true }));
    let (status, body) = post_as(&url, &path, "alice", archive).await;
    assert_eq!(status, 200, "{body}");
    until("its Point de reprise", Duration::from_secs(30), || {
        resume_point(&f, run_id).is_none()
    })
    .await;
}

#[tokio::test]
async fn without_a_repository_its_agent_learns_that_its_folder_is_empty() {
    let f = under_a_floor(|setup| setup.resume_to = Some(RUNNER_B.to_string())).await;
    let session = opened(&f, "k", json!({ "kind": "empty" }), None).await;
    let run_id = session["run_id"].as_str().unwrap();
    let folder = folder_of(&live(&f, "k", "where.md").await);
    let read = read_first(&f, &session, "__session__-iter-1.md").await;
    assert!(read.contains("PDO_LIVE_DIR"), "told at its launch: {read}");

    std::fs::write(folder.join("lost.txt"), "gone").unwrap();
    speaks(&f, run_id, &folder).await;
    ends_its_turn(&f, &session).await;
    is_set_aside(&f, &session).await;
    let answer = Some(json!({ "answer": "go on" }));
    let (status, body) = post_as(&f.daemon.url(), &format!("{K}/resume"), "alice", answer).await;
    assert_eq!(status, 200, "{body}");
    is_back(&f, &session, RUNNER_B).await;
    let there = elsewhere_than(&f, &folder).await;
    until("its folder there", Duration::from_secs(10), || {
        there.is_dir()
    })
    .await;
    assert!(!there.join("lost.txt").exists());
    let read = first_message(&f, &session).await;
    assert!(read.contains("it is empty now"), "{read}");
    assert!(read.ends_with("[pdo-answer]\ngo on"), "{read}");
}

#[tokio::test]
async fn a_restart_reads_it_back_set_aside_and_its_answer_still_resumes_it() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    seed(AGENT_YAML, vec![("w", "do it".to_string())])(root).unwrap();
    let f = daemon_at(root).await;
    let members = Some(json!({ "name": "P", "members": [root] }));
    let (status, project) = post_as(&f.daemon.url(), "/projects", "alice", members).await;
    assert_eq!(status, 201, "{project}");
    let folder = json!({ "kind": "repository_copy" });
    let session = opened(&f, "k", folder, project["id"].as_str()).await;
    let run_id = session["run_id"].as_str().unwrap();

    // Its conversation, kept by the daemon.
    let tree = runner_worktree(&f.daemon, run_id).await;
    let id = f.daemon.pinned_session_id(run_id, "__session__").await;
    let there = root
        .join("runner-home/.claude/projects")
        .join(pdo_harness::claude_transcript::encode_working_dir(&tree));
    std::fs::create_dir_all(&there).unwrap();
    let said = r#"{"type":"user","message":{"role":"user","content":"AUBERGINE"}}"#;
    std::fs::write(there.join(format!("{id}.jsonl")), format!("{said}\n")).unwrap();
    let kept = root.join(".pdo/runs").join(run_id).join("transcripts");
    until("the daemon to keep it", Duration::from_secs(20), || {
        let folders = std::fs::read_dir(&kept).into_iter().flatten().flatten();
        let mut files = folders.map(|folder| folder.path().join(format!("{id}.jsonl")));
        files.any(|file| file.is_file())
    })
    .await;
    std::fs::write(tree.join("ASK"), "").unwrap();
    session_when(&f.daemon.url(), "k", |s| s["state"] == "awaiting_user").await;
    is_set_aside(&f, &session).await;
    drop(f);

    let f = daemon_at(root).await;
    f.daemon.run_boot_recovery_tick().await;
    f.daemon.run_stale_detection_tick().await;
    let (_, still) = get_as(&f.daemon.url(), K, "alice").await;
    assert_eq!(still["state"], "awaiting_user", "{still:#}");
    assert_eq!(still["set_aside"]["phase"], "set_aside", "{still:#}");
    assert_eq!(still["set_aside"]["runner_name"], RUNNER_NAME, "{still:#}");
    assert!(f.control.runners.requests().is_empty(), "nothing asked");

    // Answered from its Run this time.
    let reply = format!("/runs/{run_id}/nodes/__session__/reply");
    let text = Some(json!({ "text": "red" }));
    let (status, body) = post_as(&f.daemon.url(), &reply, "alice", text).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["resumed"], true, "{body}");
    is_back(&f, &session, RUNNER).await;
    let read = first_message(&f, &session).await;
    assert!(read.ends_with("[pdo-answer]\nred"), "{read}");
}

#[tokio::test]
async fn a_harness_that_does_not_resume_by_identity_keeps_its_place_with_the_reason() {
    let f = under_a_floor(|_| {}).await;
    let body = json!({
        "key": "k", "kind": "agent", "folder": { "kind": "empty" },
        "config": { "harness": "opencode" }
    });
    let (status, session) = open_as(&f.daemon.url(), "alice", body).await;
    assert_eq!(status, 201, "{session}");
    let session = session_when(&f.daemon.url(), "k", |s| s["state"] == "running").await;
    live(&f, "k", "where.md").await;
    ends_its_turn(&f, &session).await;
    let (status, refused) = set_aside(&f, &session, "alice").await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(refused["error"], "node_cannot_resume", "{refused}");
    let said = refused["message"].as_str().unwrap();
    assert!(said.contains("does not resume a session"), "{said}");
    let (_, still) = get_as(&f.daemon.url(), K, "alice").await;
    assert!(still.get("set_aside").is_none(), "{still:#}");
    let run = run_state(&f.daemon, session["run_id"].as_str().unwrap()).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
}

#[tokio::test]
async fn on_the_embedded_runner_it_keeps_its_place_and_whom_its_guard_refuses_sets_nothing_aside() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = crate::hosted_sessions::daemon(envs.path()).await;
    let url = daemon.url();
    let home = tempfile::tempdir().unwrap();
    let mut body = in_path("k", "agent", home.path());
    body["pilot_guard"] = json!({ "resource": "test/note", "verb": { "action": "pilot" } });
    let (status, session) = open_as(&url, "alice", body).await;
    assert_eq!(status, 201, "{session}");
    let session = session_when(&url, "k", |s| s["state"] == "running").await;
    let id = session["id"].as_str().unwrap();

    // The hook of its harness, called by its route.
    let ended = format!("/sessions/{id}/wait-user/turn-ended");
    control.set(Refusal::parse("session:wait_user~bob").unwrap());
    let (status, refused) = post_as(&url, &ended, "bob", None).await;
    assert_eq!(status, 403, "{refused}");
    let (status, body) = post_as(&url, &ended, "alice", None).await;
    assert_eq!(status, 200, "{body}");
    let (_, waiting) = get_as(&url, K, "alice").await;
    assert_eq!(waiting["state"], "awaiting_user", "{waiting:#}");
    let (status, _) = post_as(&url, "/sessions/nobody/wait-user/turn-ended", "alice", None).await;
    assert_eq!(status, 404);

    let path = format!("/runs/{}/set-aside", session["run_id"].as_str().unwrap());
    let (status, refused) = post_as(&url, &path, "alice", Some(json!({}))).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(refused["error"], "embedded_runner", "{refused}");
    control.set(Refusal::parse("test/note:pilot~bob,session:set_aside~carol").unwrap());
    for actor in ["bob", "carol"] {
        let (status, refused) = post_as(&url, &path, actor, Some(json!({}))).await;
        assert_eq!(status, 403, "{actor}: {refused}");
    }
}
