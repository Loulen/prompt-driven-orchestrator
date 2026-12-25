//! Layer 3a — CORE-679: on the embedded Runner, a node whose tmux session is
//! still being created is *en lancement*, alive for the liveness sweep, at its
//! launch, at its recovery, in a sandboxed Run alike. A session that dies
//! right after its creation is still found; a node stopped meanwhile is not
//! kept alive; boot recovery judges on tmux alone.
//!
//! CORE-690: a Retry (or a Stop) while the session of a launch, a Restart or
//! a recovery is being created leaves no session of the replaced Tentative.
//!
//! The creation is made slow by a `tmux` in front of the real one
//! (`common/slow_tmux.rs`), so the sweep lands inside the window where the
//! node's `node_started` is logged and its session does not exist yet.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::task::JoinHandle;

use crate::common::slow_tmux::{slow_sessions, tmux_dir, SlowSessions};
use crate::common::TestDaemon;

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
async fn interrupted_with_a_conversation(daemon: &TestDaemon, run_id: &str, session: &str) {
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

    // The pass a daemon restarted runs at boot: the mark died with the
    // previous daemon, so it never counts here.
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
    interrupted_with_a_conversation(&daemon, &run_id, &session).await;
    let slow = slow_sessions(&daemon, CREATION);
    let recover = recovery(&daemon, &run_id);
    wait_in_launch(&daemon, &run_id, &session, 2).await;
    retry_leaves_only_the_second_iteration(&daemon, &slow, &run_id).await;
    let (_, body) = recover.await.unwrap();
    assert_eq!(body["mechanism"], "reattach", "{body}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stop_while_a_recovery_creates_its_session_leaves_no_agent() {
    if !tmux_available() {
        return;
    }
    let (daemon, run_id) = running_daemon().await;
    let session = session_of(&run_id);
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
