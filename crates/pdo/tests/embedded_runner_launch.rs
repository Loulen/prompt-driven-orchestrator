//! Layer 3a — CORE-679: on the embedded Runner, a node whose tmux session is
//! still being created is *en lancement*, alive for the liveness sweep, at its
//! launch, at its recovery, in a sandboxed Run alike. A session that dies
//! right after its creation is still found; a node stopped meanwhile is not
//! kept alive; boot recovery judges on tmux alone.
//!
//! CORE-690: a Retry (or a Stop) while the session of a launch, a Restart or
//! a recovery is being created leaves no session of the replaced Tentative. A
//! terminal opened while a session is being created attaches once it exists.
//!
//! The creation is made slow by a `tmux` in front of the real one
//! (`common/slow_tmux.rs`), so the sweep lands inside the window where the
//! node's `node_started` is logged and its session does not exist yet.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::protocol::Message;

use crate::common::slow_tmux::{slow_sessions, tmux_dir, SlowSessions};
use crate::common::TestDaemon;
use crate::node_import::{open_terminal, wait_role, Terminal};

const NODE: &str = "worker";
const PIPELINE: &str = "slow-start";
const CREATION: Duration = Duration::from_secs(3);

const PIPELINE_YAML: &str = r#"name: slow-start
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: worker
    name: worker
    type: agent
    isolated_worktree: false
    inputs:
      - name: in
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: worker, port: in }
  - source: { node: worker, port: out }
    target: { node: end, port: result }
"#;

fn tmux_available() -> bool {
    std::process::Command::new("tmux")
        .arg("-V")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn seed(repo: &Path) -> anyhow::Result<()> {
    let pipelines = repo.join(".pdo/pipelines");
    std::fs::create_dir_all(&pipelines)?;
    std::fs::write(pipelines.join(format!("{PIPELINE}.yaml")), PIPELINE_YAML)?;
    let git = |args: &[&str]| -> anyhow::Result<()> {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(repo)
            .output()?;
        anyhow::ensure!(out.status.success(), "git {args:?} failed");
        Ok(())
    };
    git(&["init", "-q", "-b", "main"])?;
    git(&["config", "user.email", "test@example.com"])?;
    git(&["config", "user.name", "Test"])?;
    git(&["config", "commit.gpgsign", "false"])?;
    std::fs::write(repo.join(".gitignore"), ".pdo/runs/\n")?;
    git(&["add", "."])?;
    git(&["commit", "-q", "-m", "init"])?;
    Ok(())
}

/// A daemon whose every tmux session creation takes [`CREATION`], its node
/// sessions running `tail`.
async fn slow_daemon(tail: &str) -> (TestDaemon, SlowSessions) {
    tmux_dir();
    let daemon = TestDaemon::spawn_with_override(seed, Some(tail.to_string()))
        .await
        .unwrap();
    let slow = slow_sessions(&daemon, CREATION);
    (daemon, slow)
}

/// Start a Run: `POST /runs` answers once its first node is launched, so it
/// is sent in the background and the Run read back from the list meanwhile.
async fn create_run(daemon: &TestDaemon, sandbox: Option<&str>) -> String {
    let mut body = json!({
        "pipeline": PIPELINE,
        "input": "work",
        "target_repo": daemon.target_repo(),
    });
    if let Some(mode) = sandbox {
        body["sandbox"] = json!(mode);
    }
    let url = daemon.url();
    let created = tokio::spawn(async move {
        let resp = reqwest::Client::new()
            .post(format!("{url}/runs"))
            .json(&body)
            .send()
            .await
            .unwrap();
        resp.status().as_u16()
    });
    let mut run_id = None;
    let deadline = Instant::now() + Duration::from_secs(20);
    while run_id.is_none() && Instant::now() < deadline {
        run_id = daemon
            .get_json("/runs")
            .await
            .as_array()
            .and_then(|runs| runs.first().cloned())
            .and_then(|run| run["run_id"].as_str().map(String::from));
        if created.is_finished() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    if created.is_finished() {
        assert_eq!(created.await.unwrap(), 201, "POST /runs");
    }
    let run_id = match run_id {
        Some(id) => id,
        None => daemon.get_json("/runs").await[0]["run_id"]
            .as_str()
            .expect("the Run is listed")
            .to_string(),
    };
    run_id
}

async fn command(daemon: &TestDaemon, run_id: &str, body: Value) -> (u16, Value) {
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/commands", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

async fn events(daemon: &TestDaemon, run_id: &str) -> Vec<Value> {
    daemon
        .get_json(&format!("/runs/{run_id}/events"))
        .await
        .as_array()
        .cloned()
        .unwrap_or_default()
}

async fn count(daemon: &TestDaemon, run_id: &str, kind: &str) -> usize {
    events(daemon, run_id)
        .await
        .iter()
        .filter(|e| e["kind"] == kind && e["node_id"] == NODE)
        .count()
}

async fn interruptions(daemon: &TestDaemon, run_id: &str) -> Vec<String> {
    events(daemon, run_id)
        .await
        .iter()
        .filter(|e| e["kind"] == "node_interrupted")
        .map(|e| e["payload"]["reason"].as_str().unwrap_or("").to_string())
        .collect()
}

async fn node(daemon: &TestDaemon, run_id: &str) -> Value {
    daemon.get_json(&format!("/runs/{run_id}")).await["nodes"][NODE].clone()
}

async fn wait_until<F, Fut>(what: &str, timeout: Duration, mut done: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if done().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out waiting for {what}");
}

fn session_exists(daemon: &TestDaemon, session: &str) -> bool {
    crate::common::tmux(&daemon.tmux_socket()).session_exists(session)
}

/// The `n`-th `node_started` of the worker is logged and its session does not
/// exist yet: the window where the sweep used to take it for dead.
async fn wait_in_launch(daemon: &TestDaemon, run_id: &str, session: &str, n: usize) {
    wait_until("node_started", Duration::from_secs(20), || async {
        count(daemon, run_id, "node_started").await >= n
    })
    .await;
    assert!(
        !session_exists(daemon, session),
        "the session must still be in creation for the test to mean anything"
    );
}

/// Sweeps while the session is in creation (well within [`CREATION`]).
async fn sweep_during_creation(daemon: &TestDaemon) {
    for _ in 0..3 {
        daemon.run_stale_detection_tick().await;
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

fn session_of(run_id: &str) -> String {
    pdo_session::domain::names::node_session_name(run_id, NODE, 1)
}

/// The worker of `run_id` runs, then its session dies: interrupted, its
/// conversation on disk, so its recovery re-attaches it (a resume).
pub(crate) async fn interrupted_with_a_conversation(
    daemon: &TestDaemon,
    run_id: &str,
    session: &str,
) {
    wait_until("the session", Duration::from_secs(20), || async {
        session_exists(daemon, session)
    })
    .await;
    let worktree = daemon
        .repo_root()
        .join(".pdo/runs")
        .join(run_id)
        .join("worktree");
    let dir = daemon.home().join(".claude/projects").join(
        pdo_harness::claude_transcript::encode_working_dir(&worktree),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let sid = daemon.pinned_session_id(run_id, NODE).await;
    std::fs::write(
        dir.join(format!("{sid}.jsonl")),
        include_str!("../../pdo-harness/tests/fixtures/turn_state/turn_ended.jsonl"),
    )
    .unwrap();
    // Its session dies once the launch answered: interrupted.
    crate::common::tmux(&daemon.tmux_socket()).kill(session);
    wait_until("the interruption", Duration::from_secs(20), || async {
        daemon.run_stale_detection_tick().await;
        node(daemon, run_id).await["status"] == "interrupted"
    })
    .await;
}

/// `POST` in the background: a gesture that launches answers only once its
/// launch does.
fn posted(daemon: &TestDaemon, path: String, body: Value) -> JoinHandle<(u16, Value)> {
    let url = format!("{}{path}", daemon.url());
    tokio::spawn(async move {
        let resp = reqwest::Client::new()
            .post(url)
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = resp.status().as_u16();
        (status, resp.json().await.unwrap_or(Value::Null))
    })
}

fn recovery(daemon: &TestDaemon, run_id: &str) -> JoinHandle<(u16, Value)> {
    posted(
        daemon,
        format!("/runs/{run_id}/commands"),
        json!({ "kind": "recover_node", "node_id": NODE, "iter": 1 }),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_whose_session_is_being_created_is_not_taken_for_dead() {
    if !tmux_available() {
        return;
    }
    let (daemon, _slow) = slow_daemon("exec sleep 600").await;
    let run_id = create_run(&daemon, None).await;
    let session = session_of(&run_id);
    wait_in_launch(&daemon, &run_id, &session, 1).await;

    sweep_during_creation(&daemon).await;
    assert_eq!(interruptions(&daemon, &run_id).await, Vec::<String>::new());

    wait_until("the session", Duration::from_secs(20), || async {
        session_exists(&daemon, &session)
    })
    .await;
    daemon.run_stale_detection_tick().await;
    assert_eq!(interruptions(&daemon, &run_id).await, Vec::<String>::new());
    assert_eq!(node(&daemon, &run_id).await["status"], "running");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_that_dies_right_after_its_creation_is_still_found() {
    if !tmux_available() {
        return;
    }
    let (daemon, _slow) = slow_daemon("exit 1").await;
    let run_id = create_run(&daemon, None).await;
    let session = session_of(&run_id);
    wait_in_launch(&daemon, &run_id, &session, 1).await;
    sweep_during_creation(&daemon).await;
    assert_eq!(interruptions(&daemon, &run_id).await, Vec::<String>::new());

    // The launch answers once the creation ends; the session dies at once.
    tokio::time::sleep(CREATION).await;
    wait_until("the death", Duration::from_secs(20), || async {
        daemon.run_stale_detection_tick().await;
        !interruptions(&daemon, &run_id).await.is_empty()
    })
    .await;
    let reasons = interruptions(&daemon, &run_id).await;
    assert!(reasons[0].starts_with("session_died"), "{reasons:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_recovered_while_its_session_is_being_created_is_not_taken_for_dead() {
    if !tmux_available() {
        return;
    }
    let (daemon, _slow) = slow_daemon("exec sleep 600").await;
    let run_id = create_run(&daemon, None).await;
    let session = session_of(&run_id);
    interrupted_with_a_conversation(&daemon, &run_id, &session).await;

    let recover = recovery(&daemon, &run_id);
    wait_in_launch(&daemon, &run_id, &session, 2).await;
    sweep_during_creation(&daemon).await;
    let (status, body) = recover.await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["mechanism"], "reattach", "{body}");

    assert_eq!(
        interruptions(&daemon, &run_id).await.len(),
        1,
        "only the death before the recovery"
    );
    daemon.run_stale_detection_tick().await;
    assert_eq!(interruptions(&daemon, &run_id).await.len(), 1);
    assert_eq!(node(&daemon, &run_id).await["status"], "running");
    // CORE-563: its agent was at work, and is told that its session was resumed.
    let first = std::fs::read_to_string(resume_message(&daemon, &run_id)).unwrap();
    assert!(first.starts_with("[pdo-runtime] "), "{first}");
    assert!(first.contains("carry on"), "{first}");
}

/// A fake `docker`: the container is absent then created, and the node's
/// `exec -i -t` lasts, as a real session does.
fn fake_docker(dir: &Path) -> String {
    let bin = dir.join("fake-docker");
    std::fs::write(
        &bin,
        "#!/usr/bin/env bash\n\
         case \"$1\" in\n\
         container) printf '%s' 'Error: No such container' >&2; exit 1 ;;\n\
         exec) if [ \"$2\" = -i ] && [ \"$3\" = -t ]; then exec sleep 300; fi; exit 0 ;;\n\
         *) exit 0 ;;\n\
         esac\n",
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin.to_str().unwrap().to_string()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sandboxed_node_whose_session_is_being_created_is_not_taken_for_dead() {
    if !tmux_available() {
        return;
    }
    crate::common::ensure_pdo_on_path();
    tmux_dir();
    let docker_dir = tempfile::tempdir().unwrap();
    let docker = fake_docker(docker_dir.path());
    let daemon = TestDaemon::spawn_configured(seed, move |_, config| {
        config.tmux_cmd_override = Some("exec true".into());
        config.docker_cmd_override = Some(docker);
    })
    .await
    .unwrap();
    let _slow = slow_sessions(&daemon, CREATION);
    let run_id = create_run(&daemon, Some("minimal")).await;
    let session = session_of(&run_id);
    wait_in_launch(&daemon, &run_id, &session, 1).await;

    sweep_during_creation(&daemon).await;
    assert_eq!(interruptions(&daemon, &run_id).await, Vec::<String>::new());

    wait_until("the session", Duration::from_secs(20), || async {
        session_exists(&daemon, &session)
    })
    .await;
    daemon.run_stale_detection_tick().await;
    assert_eq!(interruptions(&daemon, &run_id).await, Vec::<String>::new());
    assert_eq!(node(&daemon, &run_id).await["status"], "running");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_stopped_while_its_session_is_being_created_is_not_kept_alive() {
    if !tmux_available() {
        return;
    }
    let (daemon, _slow) = slow_daemon("exec sleep 600").await;
    let run_id = create_run(&daemon, None).await;
    let session = session_of(&run_id);
    wait_in_launch(&daemon, &run_id, &session, 1).await;

    let (status, body) = command(
        &daemon,
        &run_id,
        json!({ "kind": "kill_node", "node_id": NODE, "iter": 1 }),
    )
    .await;
    assert!((200..300).contains(&status), "{status}: {body}");

    // The creation ends: the late session is stopped, none is left.
    tokio::time::sleep(CREATION + Duration::from_secs(1)).await;
    wait_until("no session left", Duration::from_secs(20), || async {
        !session_exists(&daemon, &session)
    })
    .await;
    let status = node(&daemon, &run_id).await["status"].clone();
    assert_ne!(status, "running", "stopped, never running again");
    daemon.run_stale_detection_tick().await;
    daemon.run_stale_detection_tick().await;
    assert_eq!(interruptions(&daemon, &run_id).await, Vec::<String>::new());
    assert_eq!(node(&daemon, &run_id).await["status"], status);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn boot_recovery_judges_a_node_in_launch_on_tmux_alone() {
    if !tmux_available() {
        return;
    }
    let (daemon, _slow) = slow_daemon("exec sleep 600").await;
    let run_id = create_run(&daemon, None).await;
    let session = session_of(&run_id);
    wait_in_launch(&daemon, &run_id, &session, 1).await;

    // The pass a daemon restarted runs at boot. Its session never opened, the
    // Run's folder says so: it is no dead one, its creation is to be finished
    // (CORE-776).
    daemon.run_boot_recovery_tick().await;
    assert_eq!(interruptions(&daemon, &run_id).await, Vec::<String>::new());

    // Nothing says so any more: tmux alone does. The launch under way in the
    // daemon died with the previous one, so it never counts here.
    let run_dir = daemon.repo_root().join(".pdo/runs").join(&run_id);
    std::fs::remove_file(run_dir.join(format!(".unopened-{session}"))).unwrap();
    daemon.run_boot_recovery_tick().await;
    let node = node(&daemon, &run_id).await;
    assert_eq!(node["status"], "interrupted", "{node}");
    let reason = node["failure_reason"].as_str().unwrap_or_default();
    assert!(
        reason.contains("daemon restarted while the node held a session"),
        "{reason}"
    );
    assert!(!reason.contains("logged in"), "{reason}");
}

fn session_at(run_id: &str, iter: i64) -> String {
    pdo_session::domain::names::node_session_name(run_id, NODE, iter)
}

/// What the resumed agent of the worker reads first.
fn resume_message(daemon: &TestDaemon, run_id: &str) -> std::path::PathBuf {
    let worktree = daemon.repo_root().join(".pdo/runs").join(run_id);
    worktree.join(format!("worktree/.pdo/prompts/{NODE}-iter-1.resume.md"))
}

/// The worker asks its user something.
async fn asks(daemon: &TestDaemon, run_id: &str) {
    let path = format!("/runs/{run_id}/nodes/{NODE}/wait-user");
    let asked = json!({ "iter": 1, "message": "which one?" });
    let (status, body) = posted(daemon, path, asked).await.unwrap();
    assert_eq!(status, 200, "{body}");
}

/// A daemon at normal speed whose worker runs in a Run.
async fn running_daemon() -> (TestDaemon, String) {
    tmux_dir();
    let daemon = TestDaemon::spawn_with_override(seed, Some("exec sleep 600".into()))
        .await
        .unwrap();
    let run_id = create_run(&daemon, None).await;
    let session = session_of(&run_id);
    wait_until("the session", Duration::from_secs(20), || async {
        session_exists(&daemon, &session)
    })
    .await;
    (daemon, run_id)
}

/// The Retry of the worker, while the session of its iteration 1 is still in
/// creation, leaves its iteration 2 alone at work: the late session did come,
/// and was stopped.
async fn retry_leaves_only_the_second_iteration(
    daemon: &TestDaemon,
    slow: &SlowSessions,
    run_id: &str,
) {
    let (first, second) = (session_at(run_id, 1), session_at(run_id, 2));
    let retry = posted(
        daemon,
        format!("/runs/{run_id}/nodes/{NODE}/retry"),
        json!({}),
    );
    wait_until("both creations", Duration::from_secs(30), || async {
        slow.created(&first) == 1 && slow.created(&second) == 1
    })
    .await;
    let (status, body) = retry.await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["iter"], 2, "{body}");
    wait_until(
        "the late session stopped",
        Duration::from_secs(10),
        || async { !session_exists(daemon, &first) },
    )
    .await;
    assert!(session_exists(daemon, &second), "the new agent is at work");
    let node = node(daemon, run_id).await;
    assert_eq!(node["status"], "running", "{node}");
    assert_eq!(node["iter"], 2, "{node}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_retry_while_a_restart_creates_its_session_leaves_one_agent() {
    if !tmux_available() {
        return;
    }
    let (daemon, run_id) = running_daemon().await;
    let slow = slow_sessions(&daemon, CREATION);
    let restart = posted(
        &daemon,
        format!("/runs/{run_id}/commands"),
        json!({ "kind": "restart_node", "node_id": NODE, "iter": 1 }),
    );
    wait_in_launch(&daemon, &run_id, &session_of(&run_id), 2).await;
    retry_leaves_only_the_second_iteration(&daemon, &slow, &run_id).await;
    restart.await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_retry_while_a_recovery_creates_its_session_leaves_one_agent() {
    if !tmux_available() {
        return;
    }
    let (daemon, run_id) = running_daemon().await;
    let session = session_of(&run_id);
    asks(&daemon, &run_id).await;
    interrupted_with_a_conversation(&daemon, &run_id, &session).await;
    let slow = slow_sessions(&daemon, CREATION);
    let recover = recovery(&daemon, &run_id);
    wait_in_launch(&daemon, &run_id, &session, 2).await;
    retry_leaves_only_the_second_iteration(&daemon, &slow, &run_id).await;
    let (_, body) = recover.await.unwrap();
    assert_eq!(body["mechanism"], "reattach", "{body}");
    // CORE-563: the wait its session died on is not declared on what replaced it.
    assert_eq!(count(&daemon, &run_id, "node_awaiting_user").await, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stop_while_a_recovery_creates_its_session_leaves_no_agent() {
    if !tmux_available() {
        return;
    }
    let (daemon, run_id) = running_daemon().await;
    let session = session_of(&run_id);
    asks(&daemon, &run_id).await;
    interrupted_with_a_conversation(&daemon, &run_id, &session).await;
    let slow = slow_sessions(&daemon, CREATION);
    let recover = recovery(&daemon, &run_id);
    wait_in_launch(&daemon, &run_id, &session, 2).await;
    let stop = posted(
        &daemon,
        format!("/runs/{run_id}/nodes/{NODE}/stop"),
        json!({}),
    );
    wait_until("the late session", Duration::from_secs(20), || async {
        slow.created(&session) == 1
    })
    .await;
    let (status, body) = stop.await.unwrap();
    assert_eq!(status, 200, "{body}");
    let (_, body) = recover.await.unwrap();
    assert_eq!(body["mechanism"], "reattach", "{body}");
    // CORE-563: the wait its session died on is not declared on what replaced it.
    assert_eq!(count(&daemon, &run_id, "node_awaiting_user").await, 1);
    wait_until("no session left", Duration::from_secs(10), || async {
        !session_exists(&daemon, &session)
    })
    .await;
    assert_eq!(node(&daemon, &run_id).await["status"], "stopped");
}

/// The Run's first launch: the Retry waits for it, then stops its session.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_retry_while_the_first_launch_creates_its_session_leaves_one_agent() {
    if !tmux_available() {
        return;
    }
    let (daemon, slow) = slow_daemon("exec sleep 600").await;
    let run_id = create_run(&daemon, None).await;
    wait_in_launch(&daemon, &run_id, &session_of(&run_id), 1).await;
    retry_leaves_only_the_second_iteration(&daemon, &slow, &run_id).await;
}

/// What `terminal` shows until it shows `awaited`; panics when it ends before.
async fn drawn_until(terminal: &mut Terminal, awaited: &str) -> String {
    let mut drawn = String::new();
    let read = tokio::time::timeout(Duration::from_secs(20), async {
        while !drawn.contains(awaited) {
            match terminal.next().await {
                Some(Ok(Message::Binary(bytes))) => {
                    drawn.push_str(&String::from_utf8_lossy(&bytes));
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return false,
                Some(Ok(_)) => {}
            }
        }
        true
    })
    .await;
    assert_eq!(read, Ok(true), "the terminal never showed it: {drawn:?}");
    drawn
}

/// `terminal` ends by the daemon's Close.
async fn wait_closed(terminal: &mut Terminal) {
    tokio::time::timeout(Duration::from_secs(20), async {
        while let Some(Ok(frame)) = terminal.next().await {
            if matches!(frame, Message::Close(_)) {
                return;
            }
        }
    })
    .await
    .expect("the terminal ends");
}

/// The size of each terminal attached to `session`.
fn attached(daemon: &TestDaemon, session: &str) -> Vec<String> {
    clients(daemon, session, "#{client_width}x#{client_height}")
}

/// `format` of each tmux client attached to `session`.
fn clients(daemon: &TestDaemon, session: &str, format: &str) -> Vec<String> {
    let out = std::process::Command::new("tmux")
        .args(["-L", &daemon.tmux_socket(), "list-clients", "-t", session])
        .args(["-F", format])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(String::from)
        .collect()
}

/// The Retry of a running worker, its iteration 2 in launch.
async fn retried_slowly(tail: &str) -> (TestDaemon, SlowSessions, String, String) {
    tmux_dir();
    let daemon = TestDaemon::spawn_with_override(seed, Some(tail.into()))
        .await
        .unwrap();
    let run_id = create_run(&daemon, None).await;
    wait_until("the session", Duration::from_secs(20), || async {
        session_exists(&daemon, &session_of(&run_id))
    })
    .await;
    let slow = slow_sessions(&daemon, CREATION);
    posted(
        &daemon,
        format!("/runs/{run_id}/nodes/{NODE}/retry"),
        json!({}),
    );
    let second = session_at(&run_id, 2);
    wait_in_launch(&daemon, &run_id, &second, 2).await;
    (daemon, slow, run_id, second)
}

/// The terminal of the new iteration, opened by the Run view as soon as the
/// Retry is logged, stays open until its session exists, then attaches at the
/// browser's last size and types into it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_terminal_opened_while_a_retry_creates_its_session_attaches_once_it_exists() {
    if !tmux_available() {
        return;
    }
    let (daemon, slow, run_id, session) = retried_slowly("echo at-work; exec cat").await;
    let mut terminal = open_terminal(&daemon, &session, "posteA").await;
    for (cols, rows) in [(90, 20), (101, 31)] {
        let resize = json!({ "type": "resize", "cols": cols, "rows": rows });
        terminal
            .send(Message::Text(resize.to_string().into()))
            .await
            .unwrap();
    }
    assert_eq!(slow.created(&session), 0, "opened before its session");
    assert_eq!(
        count(&daemon, &run_id, "node_taken_over").await,
        0,
        "nobody drives a session that does not exist"
    );

    let drawn = drawn_until(&mut terminal, "at-work").await;
    assert!(!drawn.contains("find session"), "{drawn:?}");
    assert_eq!(attached(&daemon, &session), ["101x31"]);
    terminal
        .send(Message::Binary(b"typed-later\r".to_vec().into()))
        .await
        .unwrap();
    drawn_until(&mut terminal, "typed-later").await;
    wait_until("the hand taken", Duration::from_secs(10), || async {
        count(&daemon, &run_id, "node_taken_over").await == 1
    })
    .await;
    let _ = terminal.close(None).await;
    wait_until("the detach", Duration::from_secs(10), || async {
        attached(&daemon, &session).is_empty()
    })
    .await;
    assert!(session_exists(&daemon, &session), "the agent goes on");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_terminal_closed_before_its_session_exists_never_attaches() {
    if !tmux_available() {
        return;
    }
    let (daemon, slow, run_id, session) = retried_slowly("exec cat").await;
    let mut terminal = open_terminal(&daemon, &session, "posteA").await;
    terminal.close(None).await.unwrap();
    wait_closed(&mut terminal).await;
    assert_eq!(slow.created(&session), 0, "closed before its session");

    wait_until("the session", Duration::from_secs(20), || async {
        slow.created(&session) == 1
    })
    .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(attached(&daemon, &session), Vec::<String>::new());
    assert_eq!(count(&daemon, &run_id, "node_taken_over").await, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_terminal_waiting_for_a_session_stopped_meanwhile_ends() {
    if !tmux_available() {
        return;
    }
    let (daemon, slow, run_id, session) = retried_slowly("exec cat").await;
    let mut terminal = open_terminal(&daemon, &session, "posteA").await;
    let ended = tokio::time::timeout(Duration::from_millis(500), wait_closed(&mut terminal)).await;
    assert!(ended.is_err(), "it waits for its session");
    let (status, body) = command(
        &daemon,
        &run_id,
        json!({ "kind": "kill_node", "node_id": NODE, "iter": 2 }),
    )
    .await;
    assert!((200..300).contains(&status), "{status}: {body}");
    assert_eq!(slow.created(&session), 0, "stopped before its session");
    wait_closed(&mut terminal).await;
}

/// Two postes wait for the same session: once attached, the spectator's client
/// weighs nothing on the window, until the hand passes on to it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_spectator_waiting_for_the_session_attaches_as_a_spectator() {
    if !tmux_available() {
        return;
    }
    let (daemon, slow, _run_id, session) = retried_slowly("echo at-work; exec cat").await;
    let mut pilot = open_terminal(&daemon, &session, "posteA").await;
    wait_role(&mut pilot, "solo").await;
    let mut spectator = open_terminal(&daemon, &session, "posteB").await;
    wait_role(&mut spectator, "spectator").await;
    assert_eq!(slow.created(&session), 0, "opened before its session");
    drawn_until(&mut pilot, "at-work").await;
    drawn_until(&mut spectator, "at-work").await;
    let ignoring = || {
        clients(&daemon, &session, "#{client_flags}")
            .iter()
            .filter(|flags| flags.contains("ignore-size"))
            .count()
    };
    assert_eq!(attached(&daemon, &session).len(), 2);
    assert_eq!(ignoring(), 1);

    let _ = pilot.close(None).await;
    wait_until("the hand passed on", Duration::from_secs(10), || async {
        attached(&daemon, &session).len() == 1 && ignoring() == 0
    })
    .await;
}
