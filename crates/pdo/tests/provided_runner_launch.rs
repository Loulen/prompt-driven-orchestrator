//! A node that starts on a Runner an extension provides (CORE-506): its
//! session is *en lancement* from its `NodeStarted` until the Runner answers,
//! alive for the liveness sweep however long the creation takes; a node
//! stopped or restarted while its session launches leaves no session of the
//! replaced Tentative behind; the death of a session there says the memory,
//! the swap and the tmux server of the Runner's machine, never the daemon's.
//!
//! The test extension's Runner waits before each session creation as
//! `Runners::launch_as` says. The daemon waits on a launch on one of its
//! threads: on several, as in production, its API and its sweep go on
//! meanwhile. Each session writes, under the Runner's
//! `$HOME`, the pid of its shell (`<iter>.<attempt>.pid`), then waits.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::provided_runner::{agent_fixture, create_run, events, wait_for, wait_node, Fixture};
use crate::provided_runner_tentative::{pid_of, post, runs, tentatives, until_stopped};
use crate::test_extension::runners::sessions_under;

/// The session's tail: its pid written, then it waits.
const TAIL: &str = "H=\"$HOME/tentatives\"; T=\"$PDO_NODE_ITER.$PDO_ATTEMPT\"; \
     mkdir -p \"$H\"; echo $$ > \"$H/$T.pid\"; sleep 600";

/// How long the Runner takes to create each session.
const SLOW: Duration = Duration::from_secs(5);

async fn slow_fixture() -> Fixture {
    let f = agent_fixture(TAIL).await;
    f.control.runners.launch_as(SLOW.as_millis() as u64);
    f
}

fn interruptions(events: &[Value]) -> usize {
    events
        .iter()
        .filter(|e| e["kind"] == "node_interrupted" && e["node_id"] == "w")
        .count()
}

/// The sessions of the Run on the Runner's tmux.
fn runner_sessions(f: &Fixture, run_id: &str) -> Vec<String> {
    sessions_under(&f.daemon.repo_root().join("runner-root"))
        .into_iter()
        .filter(|s| s.contains(run_id) && !s.starts_with("pdo-mgr"))
        .collect()
}

/// Until `w`'s `NodeStarted` is in the log while its session is not created
/// yet: its session *en lancement*. Swept all along when `sweep`: how many
/// sweeps ran while it launched.
async fn until_launching(f: &Fixture, run_id: &str, sweep: bool) -> usize {
    let pid = tentatives(f).join("1.1.pid");
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut swept = 0;
    loop {
        let started = events(&f.daemon, run_id)
            .await
            .iter()
            .any(|e| e["kind"] == "node_started" && e["node_id"] == "w");
        assert!(
            !pid.exists() || started,
            "the session was created before its NodeStarted"
        );
        if started && !sweep {
            assert!(!pid.exists(), "the Runner created the session at once");
            return 0;
        }
        if started && pid.exists() {
            return swept;
        }
        if sweep {
            f.daemon.run_stale_detection_tick().await;
            swept += usize::from(started && !pid.exists());
        }
        assert!(Instant::now() < deadline, "w never started");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sweep_while_the_session_launches_does_not_interrupt_the_node() {
    let f = slow_fixture().await;
    let run_id = create_run(&f.daemon).await;
    // Swept again and again while the Runner creates the session.
    let swept = until_launching(&f, &run_id, true).await;
    assert!(swept >= 3, "only {swept} sweeps while the session launched");
    let pid = pid_of(&f, "1.1");
    f.daemon.run_stale_detection_tick().await;
    let run = wait_node(&f.daemon, &run_id, "w", "running").await;
    assert_eq!(
        interruptions(&events(&f.daemon, &run_id).await),
        0,
        "{run:#}"
    );
    assert!(runs(pid), "the session runs once created");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_killed_while_its_session_launches_leaves_no_session() {
    let f = slow_fixture().await;
    let run_id = create_run(&f.daemon).await;
    until_launching(&f, &run_id, false).await;
    post(
        &f,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "kill_node", "node_id": "w", "iter": 1 }),
    )
    .await;
    wait_for(
        &f.daemon,
        &run_id,
        "w no longer running",
        Duration::from_secs(30),
        |r| r["nodes"]["w"]["status"] != "running",
    )
    .await;
    // The creation ends, then nothing of it is left.
    tokio::time::sleep(SLOW + Duration::from_secs(2)).await;
    let deadline = Instant::now() + Duration::from_secs(20);
    while !runner_sessions(&f, &run_id).is_empty() {
        assert!(
            Instant::now() < deadline,
            "a session outlived its node: {:?}",
            runner_sessions(&f, &run_id)
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    if let Ok(pid) = std::fs::read_to_string(tentatives(&f).join("1.1.pid")) {
        until_stopped(
            pid.trim().parse().unwrap(),
            "the session of the killed node",
        )
        .await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restart_while_the_session_launches_leaves_only_the_new_tentative() {
    let f = slow_fixture().await;
    let run_id = create_run(&f.daemon).await;
    until_launching(&f, &run_id, false).await;
    post(
        &f,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "restart_node", "node_id": "w", "iter": 1 }),
    )
    .await;
    let second = pid_of(&f, "1.2");
    if let Ok(first) = std::fs::read_to_string(tentatives(&f).join("1.1.pid")) {
        until_stopped(first.trim().parse().unwrap(), "the replaced Tentative").await;
    }
    assert!(runs(second), "the new Tentative runs");
    assert_eq!(runner_sessions(&f, &run_id).len(), 1);
    wait_node(&f.daemon, &run_id, "w", "running").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_death_on_the_runner_says_the_memory_swap_and_tmux_of_its_machine() {
    let f = agent_fixture(TAIL).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let pid = pid_of(&f, "1.1");
    // Its process killed: the session dies on the Runner.
    let _ = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status();
    let run = wait_for(
        &f.daemon,
        &run_id,
        "w interrupted",
        Duration::from_secs(25),
        |r| r["nodes"]["w"]["status"] == "interrupted",
    )
    .await;
    let reason = run["nodes"]["w"]["failure_reason"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(reason.starts_with("session_died: "), "{run:#}");
    assert!(reason.contains("memory available "), "{reason}");
    assert!(reason.contains("swap free "), "{reason}");
    assert!(reason.contains("tmux server alive"), "{reason}");
    let interrupted = events(&f.daemon, &run_id)
        .await
        .into_iter()
        .find(|e| e["kind"] == "node_interrupted" && e["node_id"] == "w")
        .expect("the interruption");
    let diagnostics = &interrupted["payload"]["diagnostics"];
    assert!(diagnostics["mem_available_kb"].is_u64(), "{interrupted:#}");
    assert!(diagnostics["swap_free_kb"].is_u64(), "{interrupted:#}");
    assert_eq!(diagnostics["tmux_server_alive"], true, "{interrupted:#}");
}
