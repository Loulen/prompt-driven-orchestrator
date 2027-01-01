//! A Run of a Pipeline cancelled while it was set aside (ADR-0133): on no
//! Runner any more, its uncommitted work in its Point de reprise.
//!
//! - whatever starts it again (a Retry, a reopen, a Resume, a Start by hand)
//!   asks for a Runner first and brings that work there, on the Runner it left
//!   as on another one, in a sub-worktree of its own too;
//! - with no Runner for it, the gesture is refused and the Run stays ended:
//!   under a Plancher imposé nothing of it ever starts on the daemon's machine;
//! - its provider gives it the daemon's machine: its work comes there;
//! - its recover resumes the conversation, told the Run was set aside;
//! - a restart of the daemon keeps its copy on the Runner it left;
//! - never started again, its Point de reprise goes with its archive.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::provided_runner::{
    create_run, events, fixture_of, run_state, seed, wait_for, wait_node, worktree, Fixture,
    AGENT_YAML, PIPELINE,
};
use crate::provided_runner_recover_moved::{converses, dir_on_runner};
use crate::provided_runner_resume_point::{hidden_ref, until, ISOLATED_YAML, RUNNER_B};
use crate::provided_runner_set_aside::{daemon_at, waiting_in};
use crate::test_extension::runners::{Answer, RUNNER};

/// The agent of `w`: it leaves a file uncommitted then asks; started again over that file, it
/// works.
const TAIL: &str = "if [ -f untracked.txt ]; then sleep 600; else \
     echo 'in progress' > untracked.txt; \
     pdo wait-user --message 'which colour?'; sleep 600; fi";

/// The one-agent pipeline, its Run resumed on `on`; under the floor when
/// `floored`: the daemon's machine takes no Run without a Sandbox.
pub(crate) async fn fixture(yaml: &'static str, on: &str, floored: bool) -> Fixture {
    let prompts = vec![("w", "do it".to_string())];
    let f = fixture_of(yaml, prompts, |setup| {
        setup.tmux_cmd = Some(TAIL.to_string());
        setup.completion_wait_ms = 1_500;
        setup.resume_to = Some(on.to_string());
    })
    .await;
    if floored {
        let floor = reqwest::Client::new()
            .put(format!("{}/ext/test/sandbox-floor", f.daemon.url()))
            .json(&json!({ "floor": "sandboxed" }))
            .send()
            .await
            .unwrap();
        assert_eq!(floor.status(), 200);
    }
    f
}

/// `POST path`: its status and its body.
pub(crate) async fn post(f: &Fixture, path: &str, body: Value) -> (u16, Value) {
    let resp = reqwest::Client::new()
        .post(format!("{}{path}", f.daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

pub(crate) async fn command(f: &Fixture, run_id: &str, body: Value) -> (u16, Value) {
    post(f, &format!("/runs/{run_id}/commands"), body).await
}

/// A Run whose `w` left a file uncommitted on [`RUNNER`], set aside while it
/// waited, then cancelled. Where `w` worked there.
async fn cancelled_set_aside(f: &Fixture, isolated: bool) -> (String, PathBuf) {
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "awaiting_user").await;
    converses(f, &run_id, "w", isolated).await;
    let dir = dir_on_runner(f, &run_id, isolated).await;
    let (status, body) = post(f, &format!("/runs/{run_id}/set-aside"), json!({})).await;
    assert_eq!(status, 200, "{body}");
    let (status, body) = command(f, &run_id, json!({ "kind": "cancel_run" })).await;
    assert_eq!(status, 200, "{body}");
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["status"], "halted", "{run:#}");
    assert!(run["runner"].is_null(), "{run:#}");
    // What its end deletes is deleted apart, on a thread of its own.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let kept = hidden_ref(&f.daemon, &run_id);
    assert!(kept.is_some(), "its Point de reprise outlives its end");
    (run_id, dir)
}

/// What starts the node `w` of an ended Run again.
#[derive(Debug, Clone, Copy)]
enum Gesture {
    Retry,
    Reopen,
    Resume,
    Start,
}

const GESTURES: [Gesture; 4] = [
    Gesture::Retry,
    Gesture::Reopen,
    Gesture::Resume,
    Gesture::Start,
];

async fn by(f: &Fixture, run_id: &str, gesture: Gesture) -> (u16, Value) {
    let node = format!("/runs/{run_id}/nodes/w");
    match gesture {
        Gesture::Retry => post(f, &format!("{node}/retry"), json!({})).await,
        Gesture::Start => post(f, &format!("{node}/start"), json!({})).await,
        Gesture::Reopen => command(f, run_id, json!({ "kind": "reopen_run" })).await,
        Gesture::Resume => command(f, run_id, json!({ "kind": "resume_run" })).await,
    }
}

fn in_progress(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("untracked.txt")).is_ok_and(|t| t == "in progress\n")
}

/// Under a floor, `gesture` brings the Run back on `on` with its work.
async fn is_back_with_its_work(gesture: Gesture, on: &str, isolated: bool) {
    let yaml = if isolated { ISOLATED_YAML } else { AGENT_YAML };
    let f = fixture(yaml, on, true).await;
    let (run_id, left) = cancelled_set_aside(&f, isolated).await;
    let (status, body) = by(&f, &run_id, gesture).await;
    assert_eq!(status, 200, "{gesture:?}: {body}");
    let run = wait_node(&f.daemon, &run_id, "w", "running").await;
    assert_eq!(run["runner"], on, "{gesture:?}: {run:#}");
    // Asked as its Reprise would have, naming the Runner it left.
    let asked = f.control.runners.requests().pop().unwrap();
    let previous = asked.previous_runner.as_ref().map(|r| r.as_str());
    assert_eq!(previous, Some(RUNNER), "{gesture:?}");
    let dir = dir_on_runner(&f, &run_id, isolated).await;
    assert_eq!(dir == left, on == RUNNER);
    assert!(in_progress(&dir), "{gesture:?}: its work on {on}");
    if on != RUNNER {
        until("the copy left behind", Duration::from_secs(30), || {
            !left.exists()
        })
        .await;
    }
}

#[tokio::test]
async fn a_retry_brings_it_back_on_the_runner_it_left() {
    is_back_with_its_work(Gesture::Retry, RUNNER, false).await;
}

#[tokio::test]
async fn a_retry_brings_it_back_on_another_runner() {
    is_back_with_its_work(Gesture::Retry, RUNNER_B, false).await;
}

#[tokio::test]
async fn a_reopen_brings_it_back_on_another_runner() {
    is_back_with_its_work(Gesture::Reopen, RUNNER_B, false).await;
}

#[tokio::test]
async fn a_resume_brings_it_back_on_another_runner() {
    is_back_with_its_work(Gesture::Resume, RUNNER_B, false).await;
}

#[tokio::test]
async fn a_start_by_hand_brings_it_back_on_another_runner() {
    is_back_with_its_work(Gesture::Start, RUNNER_B, false).await;
}

#[tokio::test]
async fn an_isolated_node_finds_its_sub_worktree_again_on_the_runner_it_left() {
    is_back_with_its_work(Gesture::Reopen, RUNNER, true).await;
}

#[tokio::test]
async fn an_isolated_node_finds_its_sub_worktree_again_on_another_runner() {
    is_back_with_its_work(Gesture::Reopen, RUNNER_B, true).await;
}

#[tokio::test]
async fn with_no_runner_for_it_under_a_floor_nothing_of_it_starts_and_it_stays_ended() {
    let f = fixture(AGENT_YAML, RUNNER_B, true).await;
    let (run_id, _) = cancelled_set_aside(&f, false).await;
    let journal = events(&f.daemon, &run_id).await.len();
    // Every Runner full, then its provider naming the daemon's machine.
    for answer in [Answer::Wait, Answer::Embedded] {
        f.control.runners.answer(answer);
        for gesture in GESTURES {
            let (status, body) = by(&f, &run_id, gesture).await;
            assert_eq!(status, 409, "{gesture:?}: {body}");
        }
        let manager = format!("/runs/{run_id}/manager/start");
        let (status, body) = post(&f, &manager, json!({})).await;
        assert_eq!(status, 409, "{body}");
    }
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["status"], "halted", "{run:#}");
    let mut since = events(&f.daemon, &run_id).await.split_off(journal);
    // Of the watcher of its pipeline, no gesture's.
    since.retain(|e| e["kind"] != "pipeline_modified");
    assert!(since.is_empty(), "nothing written: {since:#?}");

    f.control.runners.answer(Answer::Runner);
    let (status, body) = by(&f, &run_id, Gesture::Reopen).await;
    assert_eq!(status, 200, "{body}");
    let run = wait_node(&f.daemon, &run_id, "w", "running").await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    assert!(in_progress(&dir_on_runner(&f, &run_id, false).await));
}

#[tokio::test]
async fn its_pipeline_manager_starts_on_the_runner_that_takes_it() {
    let f = fixture(AGENT_YAML, RUNNER_B, true).await;
    let (run_id, _) = cancelled_set_aside(&f, false).await;
    let manager = format!("/runs/{run_id}/manager/start");
    let (status, body) = post(&f, &manager, json!({})).await;
    assert_eq!(status, 200, "{body}");
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    assert!(in_progress(&dir_on_runner(&f, &run_id, false).await));
}

#[tokio::test]
async fn given_the_daemon_s_machine_its_work_comes_there() {
    let f = fixture(AGENT_YAML, RUNNER_B, false).await;
    let (run_id, _) = cancelled_set_aside(&f, false).await;
    f.control.runners.answer(Answer::Embedded);
    let (status, body) = by(&f, &run_id, Gesture::Reopen).await;
    assert_eq!(status, 200, "{body}");
    let run = wait_node(&f.daemon, &run_id, "w", "running").await;
    assert!(run["runner"].is_null(), "{run:#}");
    assert!(in_progress(&worktree(&f.daemon, &run_id)));
}

#[tokio::test]
async fn its_recover_resumes_the_conversation_and_no_machine_was_lost() {
    let f = fixture(AGENT_YAML, RUNNER_B, true).await;
    let (run_id, _) = cancelled_set_aside(&f, false).await;
    let recover = json!({ "kind": "recover_node", "node_id": "w", "iter": 1 });
    let (status, body) = command(&f, &run_id, recover).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["mechanism"], "reattach", "{body}");
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let dir = dir_on_runner(&f, &run_id, false).await;
    assert!(in_progress(&dir));
    let first = std::fs::read_to_string(dir.join(".pdo/prompts/w-iter-1.resume.md")).unwrap();
    assert!(first.contains("was set aside"), "{first}");
    assert!(!first.contains("was lost"), "{first}");
}

#[tokio::test]
async fn a_restart_of_the_daemon_keeps_its_copy_on_the_runner_it_left() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    seed(AGENT_YAML, vec![("w", "do it".to_string())])(root).unwrap();
    let f = daemon_at(root).await;
    let run = json!({ "pipeline": PIPELINE, "input": "hello", "target_repo": root });
    let (status, created) = post(&f, "/runs", run.clone()).await;
    assert_eq!(status, 201, "{created}");
    let run_id = created["run_id"].as_str().unwrap().to_string();
    waiting_in(root, &f, &run_id).await;
    let dir = dir_on_runner(&f, &run_id, false).await;
    // Git ignores it: in no Point de reprise, only in the copy.
    std::fs::create_dir_all(dir.join("home")).unwrap();
    std::fs::write(dir.join("home/cache"), "").unwrap();
    let (status, body) = post(&f, &format!("/runs/{run_id}/set-aside"), json!({})).await;
    assert_eq!(status, 200, "{body}");
    let (status, body) = command(&f, &run_id, json!({ "kind": "cancel_run" })).await;
    assert_eq!(status, 200, "{body}");
    drop(f);

    let f = daemon_at(root).await;
    // Another Run opens the link of that Runner, told then what it is
    // entrusted: it tidies the rest away at once.
    let (status, other) = post(&f, "/runs", run).await;
    assert_eq!(status, 201, "{other}");
    let other = other["run_id"].as_str().unwrap();
    wait_node(&f.daemon, other, "w", "running").await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(dir.join("home/cache").exists(), "its copy is kept");
    let (status, body) = by(&f, &run_id, Gesture::Reopen).await;
    assert_eq!(status, 200, "{body}");
    let limit = Duration::from_secs(60);
    let run = wait_for(&f.daemon, &run_id, "the Run to end", limit, |r| {
        r["status"] == "completed" || r["status"] == "failed"
    })
    .await;
    // Its agent completes only over the file it had left uncommitted.
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    assert!(dir.join("home/cache").exists(), "it came back in its copy");
}

#[tokio::test]
async fn archived_it_leaves_no_resume_point() {
    let f = fixture(AGENT_YAML, RUNNER, false).await;
    let (run_id, _) = cancelled_set_aside(&f, false).await;
    let archive = json!({ "kind": "cleanup_run", "force": true });
    let (status, body) = command(&f, &run_id, archive).await;
    assert_eq!(status, 200, "{body}");
    until("its Point de reprise", Duration::from_secs(30), || {
        hidden_ref(&f.daemon, &run_id).is_none()
    })
    .await;
}
