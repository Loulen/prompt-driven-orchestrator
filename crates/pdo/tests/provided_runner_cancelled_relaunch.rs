//! A Run cancelled while one of its nodes is interrupted by the loss of its
//! provided Runner (CORE-732): the relaunch its provider asks
//! (`Host::relaunch_node`), after the cancel or under way when it comes,
//! leaves the Run cancelled; a person's « Relaunch node » reopens it.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::provided_runner::{
    create_run, events, fixture_of, run_state, runner_worktree, wait_node, Fixture, AGENT_YAML,
};
use crate::provided_runner_resume_point::{holds_a_conversation, lose_the_runner, RUNNER_B};
use crate::provided_runner_tentative::{pid_of, runs, tentatives, TAIL};
use crate::test_extension::runners::{RunnerSetup, RUNNER};

/// How the core starts the lost `w` again.
#[derive(Clone, Copy, PartialEq)]
enum Path {
    /// A script: an ordinary retry.
    Script,
    /// An agent whose conversation the daemon does not hold: its recover
    /// restarts it.
    AgentRestart,
    /// An agent whose conversation the daemon holds: its recover resumes it.
    AgentResume,
}

/// Says its pid as [`TAIL`] does, then works for ever.
const ENDLESS: &str = "#!/usr/bin/env bash\nset -euo pipefail\n\
    H=\"$HOME/tentatives\"; mkdir -p \"$H\"\n\
    echo $$ > \"$H/$PDO_NODE_ITER.$PDO_ATTEMPT.pid\"\nsleep 600\n";

/// `w` at work on [`RUNNER`], its workspace there; a relaunch goes to
/// [`RUNNER_B`].
async fn at_work(path: Path) -> (Fixture, String, std::path::PathBuf) {
    at_work_with(path, |_| {}).await
}

/// [`at_work`], the Runners set up by `tweak`.
async fn at_work_with(
    path: Path,
    tweak: impl FnOnce(&mut RunnerSetup),
) -> (Fixture, String, std::path::PathBuf) {
    let (yaml, prompt): (&'static str, &str) = match path {
        Path::Script => (
            AGENT_YAML.replace("type: agent", "type: script").leak(),
            ENDLESS,
        ),
        _ => (AGENT_YAML, "do it"),
    };
    let f = fixture_of(yaml, vec![("w", prompt.to_string())], |setup| {
        setup.tmux_cmd = Some(TAIL.to_string());
        setup.completion_wait_ms = 1_500;
        setup.relaunch_to = Some(RUNNER_B.to_string());
        setup.exit_stops_its_sessions = true;
        tweak(setup);
    })
    .await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    pid_of(&f, "1.1").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    if path == Path::AgentResume {
        holds_a_conversation(&f, &run_id, &clone).await;
    }
    (f, run_id, clone)
}

/// [`at_work`], then [`RUNNER`] killed and `w` interrupted as lost.
async fn interrupted(path: Path) -> (Fixture, String) {
    let (f, run_id, clone) = at_work(path).await;
    lose_the_runner(&f, &run_id, &clone).await;
    (f, run_id)
}

async fn post(f: &Fixture, path: &str, body: Value) -> (u16, Value) {
    let resp = reqwest::Client::new()
        .post(format!("{}{path}", f.daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

async fn cancel(f: &Fixture, run_id: &str) {
    let command = json!({ "kind": "cancel_run" });
    let (status, body) = post(f, &format!("/runs/{run_id}/commands"), command).await;
    assert_eq!(status, 200, "{body}");
}

/// The kinds of the Run's log, a command by its name.
async fn log(f: &Fixture, run_id: &str) -> Vec<String> {
    let of = |e: &Value| match e["payload"]["command"].as_str() {
        Some(command) if e["kind"] == "command_issued" => command.to_string(),
        _ => e["kind"].as_str().unwrap().to_string(),
    };
    events(&f.daemon, run_id).await.iter().map(of).collect()
}

/// The answer of the test extension's route to a relaunch: refused,
/// with its reason.
fn assert_refused(body: &Value) {
    assert_eq!(body["error"], "relaunch_refused", "{body}");
    assert_eq!(body["node_id"], "w", "{body}");
    let reason = body["message"].as_str().unwrap();
    assert!(reason.contains("a person"), "{reason}");
}

/// The Run stays cancelled, nothing of `w` started after its first session.
async fn stays_cancelled(f: &Fixture, run_id: &str) {
    // Long enough for whatever a relaunch would have started to show.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let run = run_state(&f.daemon, run_id).await;
    let log = log(f, run_id).await;
    assert_eq!(run["status"], "halted", "{log:?}");
    assert_eq!(run["failure_reason"], "cancelled");
    assert!(!log.contains(&"reopen_run".to_string()), "{log:?}");
    let starts = log.iter().filter(|kind| *kind == "node_started").count();
    assert_eq!(starts, 1, "{log:?}");
    assert!(!tentatives(f).join("1.2.pid").exists());
}

async fn relaunched_after_the_cancel(path: Path) {
    let (f, run_id) = interrupted(path).await;
    cancel(&f, &run_id).await;
    let asked = f.control.runners.requests().len();

    let node = json!({ "run_id": run_id, "node_id": "w" });
    let (_, body) = post(&f, "/ext/test/runners/relaunch-node", node).await;

    assert_refused(&body);
    assert!(body["message"].as_str().unwrap().contains("Halted"));
    stays_cancelled(&f, &run_id).await;
    let log = log(&f, &run_id).await;
    assert!(!log.contains(&"node_relaunch_asked".to_string()), "{log:?}");
    assert_eq!(f.control.runners.requests().len(), asked, "a Runner asked");
}

#[tokio::test]
async fn a_script_relaunched_after_the_cancel_leaves_the_run_cancelled() {
    relaunched_after_the_cancel(Path::Script).await;
}

#[tokio::test]
async fn an_agent_restarted_after_the_cancel_leaves_the_run_cancelled() {
    relaunched_after_the_cancel(Path::AgentRestart).await;
}

#[tokio::test]
async fn an_agent_resumed_after_the_cancel_leaves_the_run_cancelled() {
    relaunched_after_the_cancel(Path::AgentResume).await;
}

/// The Run names the Runner it moved to, and its clone there.
async fn on_runner_b(f: &Fixture, run_id: &str) {
    let run = run_state(&f.daemon, run_id).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    assert_eq!(run["runner_name"], RUNNER_B, "{run:#}");
    let clone = run["runner_workspace"].as_str().unwrap();
    assert!(clone.contains(RUNNER_B), "{clone}");
}

/// A person's « Relaunch node »: the Run runs again on [`RUNNER_B`], `w` at
/// work. Its new Tentative (`<iter>.<attempt>`) and the pid of its session.
async fn a_person_relaunches(f: &Fixture, run_id: &str) -> (String, u32) {
    let (status, body) = post(f, &format!("/runs/{run_id}/nodes/w/retry"), json!({})).await;
    assert_eq!(status, 200, "{body}");
    wait_node(&f.daemon, run_id, "w", "running").await;
    assert_eq!(run_state(&f.daemon, run_id).await["status"], "running");
    on_runner_b(f, run_id).await;
    let log = events(&f.daemon, run_id).await;
    let started: Vec<&Value> = log.iter().filter(|e| e["kind"] == "node_started").collect();
    assert_eq!(started.len(), 2, "one session more: {started:?}");
    let attempt = started[1]["payload"]["attempt"].as_i64().unwrap_or(1);
    let tentative = format!("{}.{attempt}", started[1]["iter"]);
    let pid = pid_of(f, &tentative).await;
    assert!(runs(pid), "its session is live");
    (tentative, pid)
}

async fn cancelled_during_the_relaunch(path: Path) {
    let (f, run_id) = interrupted(path).await;
    // The clone of the Run on its new Runner waits until released.
    f.control.runners.clone_as(600_000, None);
    let (runners, id) = (f.control.runners.clone(), run_id.clone());
    let relaunch = tokio::spawn(async move { runners.relaunch(&id, "w").await });
    let deadline = Instant::now() + Duration::from_secs(60);
    while f.control.runners.links_asked(RUNNER_B) == 0 {
        assert!(Instant::now() < deadline, "the relaunch never reached B");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    cancel(&f, &run_id).await;
    assert!(!relaunch.is_finished(), "the relaunch is not held");
    f.control.runners.clone_as(0, None);

    let refusal = relaunch.await.unwrap().unwrap_err();
    assert_eq!(refusal.code, "relaunch_refused");
    assert!(refusal.reason.contains("Halted"), "{}", refusal.reason);
    stays_cancelled(&f, &run_id).await;
    let log = log(&f, &run_id).await;
    assert!(log.contains(&"node_relaunch_asked".to_string()), "{log:?}");
    // Moved before it was refused: its clone is there, and it says so.
    on_runner_b(&f, &run_id).await;

    a_person_relaunches(&f, &run_id).await;
}

#[tokio::test]
async fn a_run_cancelled_while_its_script_is_relaunched_stays_cancelled() {
    cancelled_during_the_relaunch(Path::Script).await;
}

#[tokio::test]
async fn a_run_cancelled_while_its_agent_is_restarted_stays_cancelled() {
    cancelled_during_the_relaunch(Path::AgentRestart).await;
}

#[tokio::test]
async fn a_run_cancelled_while_its_agent_is_resumed_stays_cancelled() {
    cancelled_during_the_relaunch(Path::AgentResume).await;
}

#[tokio::test]
async fn a_person_reopens_a_cancelled_run_by_relaunching_its_lost_script() {
    let (f, run_id) = interrupted(Path::Script).await;
    cancel(&f, &run_id).await;
    a_person_relaunches(&f, &run_id).await;
}

#[tokio::test]
async fn a_person_reopens_a_cancelled_run_by_relaunching_its_lost_agent() {
    let (f, run_id) = interrupted(Path::AgentResume).await;
    cancel(&f, &run_id).await;
    a_person_relaunches(&f, &run_id).await;
}

/// The Run a person reopened on [`RUNNER_B`] is that Runner's: presumed lost
/// then back, it gets its node back, its session not stopped as a stranger's.
#[tokio::test]
async fn a_reopened_run_gets_its_node_back_from_its_new_runner() {
    let (f, run_id, clone) = at_work_with(Path::AgentRestart, |s| s.relink_signals = true).await;
    lose_the_runner(&f, &run_id, &clone).await;
    cancel(&f, &run_id).await;
    let (_, pid) = a_person_relaunches(&f, &run_id).await;

    assert!(f.control.runners.presume_lost(RUNNER_B));
    let deadline = Instant::now() + Duration::from_secs(60);
    while !events(&f.daemon, &run_id)
        .await
        .iter()
        .any(|e| e["kind"] == "node_started" && e["payload"]["back"] == true)
    {
        assert!(Instant::now() < deadline, "w never ran on again");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    wait_node(&f.daemon, &run_id, "w", "running").await;
    assert!(runs(pid), "its session was stopped");
    on_runner_b(&f, &run_id).await;
}

/// Cancelled at work, `w` is stopped, not lost: the later loss of its Runner
/// leaves its provider nothing to relaunch.
#[tokio::test]
async fn a_node_stopped_by_the_cancel_before_the_loss_is_not_relaunched() {
    let (f, run_id, _) = at_work(Path::AgentResume).await;
    cancel(&f, &run_id).await;
    f.control.runners.kill(RUNNER);
    let deadline = Instant::now() + Duration::from_secs(60);
    while f.control.runners.running(RUNNER) {
        assert!(Instant::now() < deadline, "the Runner still runs");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let refusal = f.control.runners.relaunch(&run_id, "w").await.unwrap_err();
    assert_eq!(refusal.code, "node_not_interrupted");
    stays_cancelled(&f, &run_id).await;
}
