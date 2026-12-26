//! A node that starts on a Runner an extension provides (CORE-506): its
//! session is *en lancement* from its `NodeStarted` until the Runner answers,
//! alive for the liveness sweep however long the creation takes; a node
//! stopped or restarted while its session launches leaves no session of the
//! replaced Tentative behind; the death of a session there says the memory,
//! the swap and the tmux server of the Runner's machine, never the daemon's.
//! A Stop during the launch is recorded at once; a terminal opened during it
//! attaches once the session exists.
//!
//! The test extension's Runner waits before each session creation as
//! `Runners::launch_as` says. The daemon waits on a launch on one of its
//! threads: on several, as in production, its API and its sweep go on
//! meanwhile. Each session writes, under the Runner's
//! `$HOME`, the pid of its shell (`<iter>.<attempt>.pid`), then waits.

use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use crate::provided_runner::{agent_fixture, create_run, events, wait_for, wait_node, Fixture};
use crate::provided_runner_tentative::{pid_of, post, runs, tentatives, until_stopped};
use crate::test_extension::runners::sessions_under;

/// The session's tail: its pid written, then it waits.
const TAIL: &str = "H=\"$HOME/tentatives\"; T=\"$PDO_NODE_ITER.$PDO_ATTEMPT\"; \
     mkdir -p \"$H\"; echo $$ > \"$H/$T.pid\"; sleep 600";

/// The Runner holds each session creation until [`release`]: longer than any
/// of these tests lasts.
const HELD_MS: u64 = 120_000;
/// What « at once » means while a creation is held: room for a loaded machine.
const AT_ONCE: Duration = Duration::from_secs(20);

async fn held_fixture() -> Fixture {
    let f = agent_fixture(TAIL).await;
    f.control.runners.launch_as(HELD_MS);
    f
}

/// Let the creations held go, and the next ones at once.
fn release(f: &Fixture) {
    f.control.runners.launch_as(0);
}

/// Until `count` session creations ended on the Runner.
async fn until_launches_ended(f: &Fixture, count: usize) {
    let deadline = Instant::now() + AT_ONCE;
    while f.control.runners.launches_ended() < count {
        assert!(Instant::now() < deadline, "the creation never ended");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn interruptions(events: &[Value]) -> usize {
    events
        .iter()
        .filter(|e| e["kind"] == "node_interrupted" && e["node_id"] == "w")
        .count()
}

/// The sessions of the Run on the Runner's tmux.
fn runner_sessions(f: &Fixture, run_id: &str) -> Vec<String> {
    let tmux_tmpdir = f.control.runners.tmux_tmpdir().unwrap();
    sessions_under(&tmux_tmpdir, &f.daemon.repo_root().join("runner-root"))
        .into_iter()
        .filter(|s| s.contains(run_id) && !s.starts_with("pdo-mgr"))
        .collect()
}

/// Until `w`'s `NodeStarted` is in the log while its session is not created
/// yet: its session *en lancement*.
async fn until_launching(f: &Fixture, run_id: &str) {
    let pid = tentatives(f).join("1.1.pid");
    let deadline = Instant::now() + Duration::from_secs(60);
    while !events(&f.daemon, run_id)
        .await
        .iter()
        .any(|e| e["kind"] == "node_started" && e["node_id"] == "w")
    {
        assert!(
            !pid.exists(),
            "the session was created before its NodeStarted"
        );
        assert!(Instant::now() < deadline, "w never started");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!pid.exists(), "the Runner created the session at once");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sweep_while_the_session_launches_does_not_interrupt_the_node() {
    let f = held_fixture().await;
    let run_id = create_run(&f.daemon).await;
    until_launching(&f, &run_id).await;
    // Swept again and again while the Runner creates the session.
    for _ in 0..5 {
        f.daemon.run_stale_detection_tick().await;
    }
    release(&f);
    let pid_file = tentatives(&f).join("1.1.pid");
    let deadline = Instant::now() + AT_ONCE;
    while !pid_file.exists() {
        f.daemon.run_stale_detection_tick().await;
        assert!(Instant::now() < deadline, "the session was never created");
    }
    let pid = pid_of(&f, "1.1").await;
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
    let f = held_fixture().await;
    let run_id = create_run(&f.daemon).await;
    until_launching(&f, &run_id).await;
    // The kill is recorded at once, and answered once the creation ended.
    let url = format!("{}/runs/{run_id}/commands", f.daemon.url());
    let kill = tokio::spawn(async move {
        reqwest::Client::new()
            .post(url)
            .json(&json!({ "kind": "kill_node", "node_id": "w", "iter": 1 }))
            .send()
            .await
    });
    wait_for(
        &f.daemon,
        &run_id,
        "w no longer running",
        Duration::from_secs(30),
        |r| r["nodes"]["w"]["status"] != "running",
    )
    .await;
    // The creation ends, then nothing of it is left.
    assert!(!tentatives(&f).join("1.1.pid").exists());
    release(&f);
    assert!(kill.await.unwrap().unwrap().status().is_success());
    until_launches_ended(&f, 1).await;
    until_no_session(&f, &run_id).await;
    if let Ok(pid) = std::fs::read_to_string(tentatives(&f).join("1.1.pid")) {
        until_stopped(
            pid.trim().parse().unwrap(),
            "the session of the killed node",
        )
        .await;
    }
}

/// Wait until no session of `run_id` is left on the Runner.
async fn until_no_session(f: &Fixture, run_id: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !runner_sessions(f, run_id).is_empty() {
        assert!(
            Instant::now() < deadline,
            "a session outlived its node: {:?}",
            runner_sessions(f, run_id)
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_stopped_while_its_session_launches_is_stopped_at_once_never_died() {
    let f = held_fixture().await;
    let run_id = create_run(&f.daemon).await;
    until_launching(&f, &run_id).await;
    // The Stop waits for the launch on the Runner: answered once it ends.
    let url = format!("{}/runs/{run_id}/nodes/w/stop", f.daemon.url());
    let stop = tokio::spawn(async move { reqwest::Client::new().post(url).send().await });
    // Recorded at once, before the session exists, swept all along.
    let deadline = Instant::now() + AT_ONCE;
    loop {
        f.daemon.run_stale_detection_tick().await;
        let log = events(&f.daemon, &run_id).await;
        if log
            .iter()
            .any(|e| e["kind"] == "node_stopped" && e["node_id"] == "w")
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the stop waited for the launch: {log:#?}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    release(&f);
    assert!(stop.await.unwrap().unwrap().status().is_success());
    f.daemon.run_stale_detection_tick().await;
    let log = events(&f.daemon, &run_id).await;
    assert_eq!(interruptions(&log), 0, "{log:#?}");
    until_no_session(&f, &run_id).await;
}

fn take_overs(events: &[Value]) -> usize {
    events
        .iter()
        .filter(|e| e["kind"] == "node_taken_over" && e["node_id"] == "w")
        .count()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_terminal_opened_while_the_session_launches_attaches_once_it_exists() {
    let f = held_fixture().await;
    let run_id = create_run(&f.daemon).await;
    until_launching(&f, &run_id).await;
    let session = format!("pdo-{run_id}-w-iter-1");
    let (mut ws, _) =
        tokio_tungstenite::connect_async(format!("ws://{}/sessions/{session}/pty", f.daemon.addr))
            .await
            .expect("the terminal opens");
    // While it launches: the terminal waits, and nobody took the hand yet.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(
        !tentatives(&f).join("1.1.pid").exists(),
        "the session was created at once"
    );
    assert_eq!(take_overs(&events(&f.daemon, &run_id).await), 0);
    release(&f);
    // Once created, the session draws in the terminal.
    let drawn = tokio::time::timeout(AT_ONCE, async {
        loop {
            match ws.next().await {
                Some(Ok(Message::Binary(bytes))) if !bytes.is_empty() => return true,
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return false,
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    assert_eq!(
        drawn,
        Ok(true),
        "the terminal ended before its session existed"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while take_overs(&events(&f.daemon, &run_id).await) == 0 {
        assert!(Instant::now() < deadline, "the attach took no hand");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let _ = ws.close(None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restart_while_the_session_launches_leaves_only_the_new_tentative() {
    let f = held_fixture().await;
    let run_id = create_run(&f.daemon).await;
    until_launching(&f, &run_id).await;
    let command = format!("/runs/{run_id}/commands");
    let restart = post(
        &f,
        &command,
        json!({ "kind": "restart_node", "node_id": "w", "iter": 1 }),
    );
    // Asked while the first session is still held.
    tokio::pin!(restart);
    let answered = tokio::select! {
        _ = &mut restart => true,
        () = tokio::time::sleep(Duration::from_secs(1)) => false,
    };
    assert!(!tentatives(&f).join("1.1.pid").exists());
    release(&f);
    if !answered {
        restart.await;
    }
    until_launches_ended(&f, 2).await;
    let second = pid_of(&f, "1.2").await;
    if let Ok(first) = std::fs::read_to_string(tentatives(&f).join("1.1.pid")) {
        until_stopped(first.trim().parse().unwrap(), "the replaced Tentative").await;
    }
    assert!(runs(second), "the new Tentative runs");
    assert_eq!(runner_sessions(&f, &run_id).len(), 1);
    wait_node(&f.daemon, &run_id, "w", "running").await;
}

type Answer = tokio::task::JoinHandle<reqwest::Result<reqwest::Response>>;

/// `body` posted to `path`, its answer awaited later.
fn post_later(f: &Fixture, path: &str, body: Value) -> Answer {
    let url = format!("{}{path}", f.daemon.url());
    tokio::spawn(async move { reqwest::Client::new().post(url).json(&body).send().await })
}

/// A Run whose `w` runs again by a Restart, its session held on the Runner.
/// Now and then a Restart is refused once its agent is stopped (CORE-727):
/// this leaves it open until that task is settled, and takes another Run.
async fn a_restart_held() -> (Fixture, String, Answer) {
    for _ in 0..10 {
        let f = agent_fixture(TAIL).await;
        let run_id = create_run(&f.daemon).await;
        pid_of(&f, "1.1").await;
        until_launches_ended(&f, 1).await;
        f.control.runners.launch_as(HELD_MS);
        let restart = post_later(
            &f,
            &format!("/runs/{run_id}/commands"),
            json!({ "kind": "restart_node", "node_id": "w", "iter": 1 }),
        );
        let deadline = Instant::now() + AT_ONCE;
        while !restart.is_finished() {
            if logged(&f, &run_id, "node_started").await == 2 {
                return (f, run_id, restart);
            }
            assert!(Instant::now() < deadline, "no node_started number 2");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let refused = restart.await.unwrap().unwrap();
        assert_eq!(refused.status(), 409);
        let body: Value = refused.json().await.unwrap();
        assert_eq!(body["error"], "restart_refused", "{body:#}");
        assert_eq!(body["session_killed"], true, "{body:#}");
    }
    panic!("ten Restarts in a row were refused");
}

/// CORE-690: the Restart's session is held on the Runner when the Retry opens
/// the next iteration.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_retry_while_a_restart_launches_leaves_only_the_next_iteration() {
    let (f, run_id, restart) = a_restart_held().await;
    let retry = post_later(&f, &format!("/runs/{run_id}/nodes/w/retry"), json!({}));
    until_logged(&f, &run_id, "node_stopped", 1).await;
    assert!(
        !tentatives(&f).join("1.2.pid").exists(),
        "the Restart's session was created at once"
    );
    release(&f);
    let retried = retry.await.unwrap().unwrap();
    assert!(retried.status().is_success(), "{}", retried.status());
    restart.await.unwrap().unwrap();
    until_launches_ended(&f, 3).await;
    let next = pid_of(&f, "2.1").await;
    if let Ok(late) = std::fs::read_to_string(tentatives(&f).join("1.2.pid")) {
        until_stopped(late.trim().parse().unwrap(), "the Restart's session").await;
    }
    assert!(runs(next), "the next iteration runs");
    assert_eq!(
        runner_sessions(&f, &run_id),
        [format!("pdo-{run_id}-w-iter-2")]
    );
    wait_node(&f.daemon, &run_id, "w", "running").await;
}

/// How many events `kind` of `w` the log holds.
async fn logged(f: &Fixture, run_id: &str, kind: &str) -> usize {
    events(&f.daemon, run_id)
        .await
        .iter()
        .filter(|e| e["kind"] == kind && e["node_id"] == "w")
        .count()
}

/// Until `w` has `count` events `kind` in the log.
async fn until_logged(f: &Fixture, run_id: &str, kind: &str, count: usize) {
    let deadline = Instant::now() + AT_ONCE;
    while logged(f, run_id, kind).await < count {
        assert!(Instant::now() < deadline, "no {kind} number {count}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_death_on_the_runner_says_the_memory_swap_and_tmux_of_its_machine() {
    let f = agent_fixture(TAIL).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let pid = pid_of(&f, "1.1").await;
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
