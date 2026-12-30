//! A provided Runner lost while it launches the session of a node (CORE-732):
//! the launch fails on its closed link before the provider declares the loss.
//! The node reads as lost with its Runner all the same, and that provider can
//! relaunch it.
//!
//! The Runner holds each session creation (`Runners::launch_as`) while the
//! test kills it; the daemon waits on a launch on one of its threads, hence
//! several of them.

use std::time::{Duration, Instant};

use pdo::extension_api::RelaunchMechanism;

use crate::provided_runner::{
    create_run, events, fixture_of, run_state, wait_for, wait_node, Fixture, AGENT_YAML,
};
use crate::provided_runner_resume_point::RUNNER_B;
use crate::provided_runner_tentative::{pid_of, runs, TAIL};
use crate::test_extension::runners::{RUNNER, RUNNER_NAME};

/// Longer than the test lasts.
const HELD_MS: u64 = 120_000;

/// Says its pid as [`TAIL`] does, then works for ever.
const ENDLESS: &str = "#!/usr/bin/env bash\nset -euo pipefail\n\
    H=\"$HOME/tentatives\"; mkdir -p \"$H\"\n\
    echo $$ > \"$H/$PDO_NODE_ITER.$PDO_ATTEMPT.pid\"\nsleep 600\n";

/// The launch of `w` held on [`RUNNER`]; a relaunch goes to [`RUNNER_B`].
async fn launching(yaml: String, prompt: &str) -> (Fixture, String) {
    let f = fixture_of(yaml.leak(), vec![("w", prompt.to_string())], |setup| {
        setup.tmux_cmd = Some(TAIL.to_string());
        setup.relaunch_to = Some(RUNNER_B.to_string());
        setup.exit_stops_its_sessions = true;
    })
    .await;
    f.control.runners.launch_as(HELD_MS);
    let run_id = create_run(&f.daemon).await;
    let deadline = Instant::now() + Duration::from_secs(60);
    while !events(&f.daemon, &run_id)
        .await
        .iter()
        .any(|e| e["kind"] == "node_started")
    {
        assert!(Instant::now() < deadline, "w never started");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    (f, run_id)
}

async fn lost_while_launching(yaml: String, prompt: &str) {
    let (f, run_id) = launching(yaml, prompt).await;
    f.control.runners.kill(RUNNER);

    let run = wait_for(
        &f.daemon,
        &run_id,
        "w lost with its Runner",
        Duration::from_secs(30),
        |r| r["awaiting_reason_code"] == "runner_lost",
    )
    .await;
    assert_eq!(run["status"], "awaiting_user", "{run:#}");
    let w = &run["nodes"]["w"];
    assert_eq!(w["status"], "interrupted", "{run:#}");
    let told = format!("runner_lost: the Runner {RUNNER_NAME} was declared lost");
    let reason = w["failure_reason"].as_str().unwrap();
    assert!(reason.starts_with(&told), "{reason}");

    f.control.runners.launch_as(0);
    let relaunched = f.control.runners.relaunch(&run_id, "w").await;
    assert_eq!(relaunched, Ok(RelaunchMechanism::Restarted));
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let log = events(&f.daemon, &run_id).await;
    let started = log.iter().rfind(|e| e["kind"] == "node_started").unwrap();
    let attempt = started["payload"]["attempt"].as_i64().unwrap_or(1);
    let pid = pid_of(&f, &format!("{}.{attempt}", started["iter"])).await;
    assert!(runs(pid), "its session is live");
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["status"], "running", "{run:#}");
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_script_lost_while_it_launches_is_relaunched_by_its_provider() {
    let script = AGENT_YAML.replace("type: agent", "type: script");
    lost_while_launching(script, ENDLESS).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_agent_lost_while_it_launches_is_relaunched_by_its_provider() {
    lost_while_launching(AGENT_YAML.to_string(), "do it").await;
}

/// Its sub-worktree went with the lost Runner: made again on the other.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_isolated_agent_lost_while_it_launches_is_relaunched_by_its_provider() {
    let isolated = "type: agent\n    isolated_worktree: true";
    let yaml = AGENT_YAML.replace("type: agent", isolated);
    lost_while_launching(yaml, "do it").await;
}
