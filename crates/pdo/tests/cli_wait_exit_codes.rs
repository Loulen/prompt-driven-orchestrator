//! Layer 3a — the exit codes of `pdo wait-user` and `pdo run wait` (ADR-0069),
//! through the real binary: part of the same public contract as
//! `pdo complete`'s (`cli_complete_does_not_panic.rs`).
//!
//! `3` — `wait-user` refused, still your turn · `2` — `run wait` timed out, not
//! a failure (nothing on stdout) · `1` — `run wait` whose daemon never answered;
//! a daemon lost mid-wait is retried with the same `since` (CORE-558).

use std::io::Write;
use std::process::{Command, Stdio};

use crate::common::TestDaemon;
use crate::declared_wait::{
    complete_node, create_run, get_json, seed, wait_node_status, write_output, CHILD, PARENT,
};

/// Run the real binary as the agent of `run_id`/`node_id`, on a blocking task
/// so the host runtime keeps serving the daemon the binary is waiting on.
async fn pdo_as_node(
    daemon: &TestDaemon,
    run_id: &str,
    node_id: &str,
    args: &[&str],
) -> (Option<i32>, String, String) {
    pdo_as_node_at(&daemon.url(), run_id, node_id, args).await
}

/// [`pdo_as_node`] with the daemon reached at `url`.
async fn pdo_as_node_at(
    url: &str,
    run_id: &str,
    node_id: &str,
    args: &[&str],
) -> (Option<i32>, String, String) {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let (url, run_id, node_id) = (url.to_string(), run_id.to_string(), node_id.to_string());
    let output = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_pdo"))
            .args(&args)
            .env("PDO_RUN_ID", &run_id)
            .env("PDO_NODE_ID", &node_id)
            .env("PDO_NODE_ITER", "1")
            .env("PDO_DAEMON_URL", &url)
            .output()
            .expect("failed to spawn pdo")
    })
    .await
    .expect("blocking task panicked");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(!stderr.contains("panicked"), "pdo panicked: {stderr}");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr,
    )
}

/// Exit `3`: the node's tmux session is gone, so the daemon refuses the wait
/// (`409 node_session_not_live`) and the node is still the caller's.
#[tokio::test]
async fn pdo_wait_user_exits_3_on_a_refusal() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, PARENT, None).await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    let session = pdo_session::domain::names::node_session_name(&run_id, "worker", 1);
    let killed = Command::new("tmux")
        .args(["-L", &daemon.tmux_socket(), "kill-session", "-t", &session])
        .status()
        .unwrap();
    assert!(killed.success(), "kill-session {session}");

    let (code, _, stderr) = pdo_as_node(
        &daemon,
        &run_id,
        "worker",
        &["wait-user", "--message", "anyone?"],
    )
    .await;
    assert_eq!(code, Some(3), "stderr=\n{stderr}");
    assert!(stderr.contains("REFUSED"), "stderr=\n{stderr}");
    assert!(
        stderr.contains("node_session_not_live"),
        "stderr=\n{stderr}"
    );
    assert!(
        stderr.contains("Do NOT run `pdo fail`"),
        "stderr=\n{stderr}"
    );
}

/// Exit `2`: a child is still working when `--timeout` elapses. Not a failure:
/// the agent loops and calls again, and stdout stays empty.
#[tokio::test]
async fn pdo_run_wait_exits_2_on_a_timeout() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let parent = create_run(&daemon, PARENT, None).await;
    wait_node_status(&daemon, &parent, "worker", "running").await;
    let child = create_run(&daemon, CHILD, Some((parent.as_str(), "worker"))).await;
    wait_node_status(&daemon, &child, "doer", "running").await;

    let (code, stdout, stderr) = pdo_as_node(
        &daemon,
        &parent,
        "worker",
        &["run", "wait", "--timeout", "1"],
    )
    .await;
    assert_eq!(code, Some(2), "stdout=\n{stdout}\nstderr=\n{stderr}");
    assert!(
        stdout.trim().is_empty(),
        "a timeout prints nothing: {stdout}"
    );
}

/// A TCP relay in front of the daemon, on a fixed port, that can go away and
/// come back: the daemon restarting, as `pdo run wait` sees it.
struct Relay {
    addr: std::net::SocketAddr,
    upstream: std::net::SocketAddr,
    task: Option<tokio::task::JoinHandle<()>>,
    /// Notified on every connection the relay accepts.
    accepted: std::sync::Arc<tokio::sync::Notify>,
}

impl Relay {
    async fn open(upstream: std::net::SocketAddr) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let mut relay = Self {
            addr,
            upstream,
            task: None,
            accepted: Default::default(),
        };
        relay.serve(listener);
        relay
    }

    fn serve(&mut self, listener: tokio::net::TcpListener) {
        let (upstream, accepted) = (self.upstream, self.accepted.clone());
        self.task = Some(tokio::spawn(async move {
            let mut conns = tokio::task::JoinSet::new();
            while let Ok((mut inbound, _)) = listener.accept().await {
                accepted.notify_one();
                conns.spawn(async move {
                    if let Ok(mut out) = tokio::net::TcpStream::connect(upstream).await {
                        let _ = tokio::io::copy_bidirectional(&mut inbound, &mut out).await;
                    }
                });
            }
        }));
    }

    /// Drop the listener and every open connection: requests in flight fail,
    /// new ones are refused.
    async fn close(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
            let _ = task.await;
        }
    }

    async fn reopen(&mut self) {
        let listener = tokio::net::TcpListener::bind(self.addr).await.unwrap();
        self.serve(listener);
    }

    fn url(&self) -> String {
        format!("http://{}", self.addr)
    }
}

/// CORE-558: the daemon goes away while `pdo run wait` waits, a child settles
/// meanwhile, the daemon comes back. The call reconnects with the same `since`
/// and returns the child, instead of exiting 1 on the first error.
#[tokio::test]
async fn pdo_run_wait_reconnects_and_returns_the_child_settled_during_the_outage() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let parent = create_run(&daemon, PARENT, None).await;
    wait_node_status(&daemon, &parent, "worker", "running").await;
    let child = create_run(&daemon, CHILD, Some((parent.as_str(), "worker"))).await;
    wait_node_status(&daemon, &child, "doer", "running").await;

    let mut relay = Relay::open(daemon.addr).await;
    let url = relay.url();
    let parent_id = parent.clone();
    let waiting = tokio::spawn(async move {
        pdo_as_node_at(
            &url,
            &parent_id,
            "worker",
            &["run", "wait", "--timeout", "120"],
        )
        .await
    });
    // The first long-poll is in flight; the daemon goes away under it.
    tokio::time::timeout(
        std::time::Duration::from_secs(30),
        relay.accepted.notified(),
    )
    .await
    .expect("pdo run wait never reached the relay");
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    relay.close().await;

    write_output(&daemon, &child, "doer", "work");
    let (status, body) = complete_node(&daemon, &child, "doer").await;
    assert_eq!(status, 200, "{body:?}");
    wait_node_status(&daemon, &child, "doer", "completed").await;
    // At least one reconnection attempt meets the closed port.
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    relay.reopen().await;

    let (code, stdout, stderr) = waiting.await.unwrap();
    assert_eq!(code, Some(0), "stdout=\n{stdout}\nstderr=\n{stderr}");
    let line: serde_json::Value = serde_json::from_str(stdout.trim()).expect("one JSON line");
    assert_eq!(line["run_id"], child, "{stdout}");
    assert_eq!(line["status"], "completed");
    assert!(
        stderr.contains("retrying in") && stderr.contains("with the same since"),
        "stderr=\n{stderr}"
    );
    assert!(stderr.contains("reconnected"), "stderr=\n{stderr}");
}

/// Exit `1` at once when the very first request cannot connect: a wrong
/// `PDO_DAEMON_URL` fails fast, with no retry, whatever `--timeout` says.
#[tokio::test]
async fn pdo_run_wait_exits_1_when_the_daemon_never_answered() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let started = std::time::Instant::now();
    let (code, stdout, stderr) =
        pdo_as_node_at(&url, "r", "n", &["run", "wait", "--timeout", "30"]).await;
    assert_eq!(code, Some(1), "stderr=\n{stderr}");
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert!(stdout.trim().is_empty(), "{stdout}");
    assert!(stderr.contains("FAILED to reach the daemon"), "{stderr}");
    assert!(!stderr.contains("retrying"), "{stderr}");
}

/// The real binary as the harness's hook of `run_id`/`node_id` runs it, with
/// `stdin` as the hook's JSON input (CORE-349).
async fn pdo_as_hook(
    daemon: &TestDaemon,
    run_id: &str,
    args: &[&str],
    stdin: &str,
) -> (Option<i32>, String) {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let (url, run_id, stdin) = (daemon.url(), run_id.to_string(), stdin.to_string());
    let output = tokio::task::spawn_blocking(move || {
        let mut child = Command::new(env!("CARGO_BIN_EXE_pdo"))
            .args(&args)
            .env("PDO_RUN_ID", &run_id)
            .env("PDO_NODE_ID", "worker")
            .env("PDO_NODE_ITER", "1")
            .env("PDO_DAEMON_URL", &url)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("failed to spawn pdo");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    })
    .await
    .expect("blocking task panicked");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(!stderr.contains("panicked"), "pdo panicked: {stderr}");
    assert!(
        output.stdout.is_empty(),
        "a hook prints nothing on stdout, which the harness would parse"
    );
    (output.status.code(), stderr)
}

/// The kinds of the Run's events, in order, but `pipeline_modified`: the pipeline
/// watcher appends it on its own clock, when it notices late the files the Run's
/// creation wrote (a loaded machine), and it is never the hook's.
async fn event_kinds_but_the_watchers(daemon: &TestDaemon, run_id: &str) -> Vec<String> {
    get_json(daemon, &format!("/runs/{run_id}/events"))
        .await
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap().to_string())
        .filter(|kind| kind != "pipeline_modified")
        .collect()
}

/// CORE-349: the hook before the native question tool declares the wait, the
/// banner read off its JSON input; the hook after it lifts the wait.
#[tokio::test]
async fn the_hooks_of_the_native_question_tool_declare_then_lift_the_wait() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, PARENT, None).await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;

    let input = serde_json::json!({
        "hook_event_name": "PreToolUse",
        "tool_name": "AskUserQuestion",
        "tool_input": { "questions": [
            { "question": "Strip or card?" },
            { "question": "Dark theme?" },
            { "question": "Which font?" }
        ] }
    })
    .to_string();
    let (code, stderr) = pdo_as_hook(&daemon, &run_id, &["wait-user", "--hook"], &input).await;
    assert_eq!(code, Some(0), "stderr=\n{stderr}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["worker"]["status"], "awaiting_user");
    assert_eq!(run["awaiting_reason"], "Strip or card? (+2)");

    let (code, stderr) = pdo_as_hook(&daemon, &run_id, &["wait-user", "--lift"], "{}").await;
    assert_eq!(code, Some(0), "stderr=\n{stderr}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["worker"]["status"], "running");
    let events = get_json(&daemon, &format!("/runs/{run_id}/events")).await;
    let resumed = events
        .as_array()
        .unwrap()
        .iter()
        .rfind(|e| e["kind"] == "node_resumed")
        .expect("node_resumed");
    assert_eq!(resumed["payload"]["source"], "harness_answer");

    // Nothing left to lift: exit 0, nothing written.
    let before = event_kinds_but_the_watchers(&daemon, &run_id).await;
    let (code, _) = pdo_as_hook(&daemon, &run_id, &["wait-user", "--lift"], "{}").await;
    assert_eq!(code, Some(0));
    let after = event_kinds_but_the_watchers(&daemon, &run_id).await;
    assert_eq!(after, before);
}

/// CORE-364: the `Stop` hook's turn end declares the `turn_ended` wait of the
/// interactive node, and refreshes its own on a new turn end (CORE-495); the
/// typed answer path stays the lift.
#[tokio::test]
async fn the_turn_end_hook_declares_the_wait_of_an_interactive_node_once() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, PARENT, None).await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;

    let (code, stderr) = pdo_as_hook(&daemon, &run_id, &["wait-user", "--turn-ended"], "{}").await;
    assert_eq!(code, Some(0), "stderr=\n{stderr}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["status"], "awaiting_user");
    assert_eq!(run["nodes"]["worker"]["status"], "awaiting_user");
    assert_eq!(run["nodes"]["worker"]["awaiting"]["cause"], "turn_ended");

    // A second turn end (the agent resumed on its own and ended a new turn
    // before the sweep saw it, CORE-495): exit 0, the same wait, dated anew.
    let since = run["nodes"]["worker"]["awaiting"]["since"].clone();
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    let (code, _) = pdo_as_hook(&daemon, &run_id, &["wait-user", "--turn-ended"], "{}").await;
    assert_eq!(code, Some(0));
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["worker"]["awaiting"]["cause"], "turn_ended");
    assert_ne!(run["nodes"]["worker"]["awaiting"]["since"], since, "{run}");
}

/// A turn end never replaces a wait the agent declared: exit 0, nothing written.
#[tokio::test]
async fn the_turn_end_hook_writes_nothing_over_a_declared_wait() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, PARENT, None).await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;
    let (status, body) =
        crate::declared_wait::wait_user(&daemon, &run_id, "worker", Some("A or B?")).await;
    assert_eq!(status, 200, "{body}");
    let before = event_kinds_but_the_watchers(&daemon, &run_id).await;
    let (code, _) = pdo_as_hook(&daemon, &run_id, &["wait-user", "--turn-ended"], "{}").await;
    assert_eq!(code, Some(0));
    let after = event_kinds_but_the_watchers(&daemon, &run_id).await;
    assert_eq!(after, before);
}

/// An unreadable hook input still declares the wait, without a message.
#[tokio::test]
async fn an_unreadable_hook_input_declares_the_wait_without_a_message() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, PARENT, None).await;
    wait_node_status(&daemon, &run_id, "worker", "running").await;

    let (code, stderr) = pdo_as_hook(&daemon, &run_id, &["wait-user", "--hook"], "not json").await;
    assert_eq!(code, Some(0), "stderr=\n{stderr}");
    let run = get_json(&daemon, &format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["worker"]["status"], "awaiting_user");
    assert!(run["awaiting_reason"].is_null(), "{run}");
}

/// The hook modes stay out of the help: they are not an agent's commands.
#[test]
fn the_hook_modes_are_out_of_the_help() {
    let output = Command::new(env!("CARGO_BIN_EXE_pdo"))
        .args(["wait-user", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("--message"), "{help}");
    assert!(!help.contains("--lift"), "{help}");
    assert!(!help.contains("--hook"), "{help}");
    assert!(!help.contains("--turn-ended"), "{help}");
}
