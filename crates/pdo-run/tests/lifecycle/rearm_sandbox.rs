//! Every gesture that drives an ended sandboxed Run again, and its Pipeline
//! Manager, brings its container up before anything is written: a preparation
//! that fails leaves the Run as it was.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use pdo_runner::adapters::embedded::testing::FakeTmux;
use pdo_session::domain::names::{manager_session_name, shell_session_name};
use pdo_workspace::adapters::git::worktrees::worktree_dir_for_run;
use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::harness::event_log::{project, Event, EventKind, RunState, RunStatus, SandboxPrepState};
use crate::harness::*;
use crate::helpers::*;

const RUN: &str = "sandboxed";
const RESUME: &str = r#"{"kind":"resume_run"}"#;
const REOPEN: &str = r#"{"kind":"reopen_run"}"#;
const MANAGER: &str = "manager/start";
const STOP_MANAGER: &str = "manager/stop";

/// A docker whose containers are always up. While `hold` exists in `dir`, it
/// says it was called (`called`) and waits; while `unreachable` does, no
/// container reaches the daemon.
fn docker(dir: &Path) -> String {
    let bin = dir.join("docker");
    let at = dir.display();
    let script = format!(
        "#!/usr/bin/env bash\n\
         echo \"$1\" >> '{at}/calls'\n\
         while [ -f '{at}/hold' ]; do touch '{at}/called'; sleep 0.05; done\n\
         case \"$1\" in\n\
         container) printf 'true' ;;\n\
         exec) [ ! -f '{at}/unreachable' ] ;;\n\
         esac\n"
    );
    std::fs::write(&bin, script).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin.display().to_string()
}

/// A [`docker`] whose container is stopped until `start`, and again after
/// `stop`: `up` in `dir` says it runs.
fn stopped_docker(dir: &Path) -> String {
    let bin = docker(dir);
    let at = dir.display();
    let script = std::fs::read_to_string(&bin)
        .unwrap()
        .replace(
            "container) printf 'true' ;;",
            &format!(
                "container) [ -f '{at}/up' ] && printf 'true' || printf 'false' ;;\n\
                 start) touch '{at}/up' ;;\n\
                 stop) rm -f '{at}/up' ;;"
            ),
        )
        .replace("exec) [ !", &format!("exec) [ -f '{at}/up' ] && [ !"));
    std::fs::write(&bin, script).unwrap();
    bin
}

struct Sandboxed {
    state: Arc<TestState>,
    root: tempfile::TempDir,
    tmux: Arc<FakeTmux>,
}

impl Sandboxed {
    /// A Run whose sandbox preparation started, then what `log` says.
    async fn new(docker: impl Fn(&Path) -> String, log: &[EventKind]) -> Self {
        Self::with_sessions(docker, log, &[]).await
    }

    /// [`Self::new`], with `sessions` alive in its tmux.
    async fn with_sessions(
        docker: impl Fn(&Path) -> String,
        log: &[EventKind],
        sessions: &[String],
    ) -> Self {
        let root = tempfile::tempdir().unwrap();
        write_test_pipeline(root.path(), "p");
        let tmux = Arc::new(FakeTmux::default());
        tmux.sessions.lock().unwrap().extend(sessions.to_vec());
        let build = Build {
            tmux: Some(tmux.clone()),
            docker_cmd_override: Some(docker(root.path())),
            ..Build::default()
        };
        let state = build_with(root.path().to_path_buf(), None, build).await;
        seed_sandboxed_run_mid_prep(&state, RUN, "p").await;
        let run = Self { state, root, tmux };
        for kind in log {
            run.log(kind.clone()).await;
        }
        run
    }

    async fn log(&self, kind: EventKind) {
        seed_run_terminal(&self.state, RUN, kind).await;
    }

    fn file(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    async fn events(&self) -> Vec<Event> {
        load_events(&self.state.db, RUN).await.unwrap()
    }

    async fn run(&self) -> RunState {
        project(&self.events().await).unwrap()
    }

    async fn command(&self, body: &str) -> (StatusCode, Value) {
        send(&self.state, "commands", body).await
    }

    async fn start_manager(&self) -> (StatusCode, Value) {
        send(&self.state, MANAGER, "").await
    }

    /// The command `body` sent apart, as [`Self::held_at`].
    async fn held(&self, body: &'static str) -> tokio::task::JoinHandle<(StatusCode, Value)> {
        self.held_at("commands", body).await
    }

    /// `body` posted apart on `path`, its preparation held: answered once
    /// `release`d.
    async fn held_at(
        &self,
        path: &'static str,
        body: &'static str,
    ) -> tokio::task::JoinHandle<(StatusCode, Value)> {
        std::fs::write(self.file("hold"), "").unwrap();
        let state = self.state.clone();
        let answer = tokio::spawn(async move { send(&state, path, body).await });
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while !self.file("called").exists() {
            assert!(tokio::time::Instant::now() < deadline, "docker not called");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        answer
    }

    /// What docker was asked, first words only.
    fn docker_calls(&self) -> Vec<String> {
        let calls = std::fs::read_to_string(self.file("calls")).unwrap_or_default();
        calls.lines().map(String::from).collect()
    }

    fn release(&self) {
        std::fs::remove_file(self.file("hold")).unwrap();
    }
}

/// `body` posted on `path` of the Run.
async fn send(state: &Arc<TestState>, path: &str, body: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(format!("/runs/{RUN}/{path}"));
    let request = match body {
        "" => request.body(Body::empty()),
        body => request
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())),
    };
    let router = build_router(state.clone());
    let answer = router.oneshot(request.unwrap()).await.unwrap();
    (answer.status(), response_json(answer).await)
}

fn no_docker(_: &Path) -> String {
    "/nonexistent/pdo-no-docker".into()
}

#[tokio::test]
async fn a_gesture_its_sandbox_refuses_leaves_the_run_as_it_was() {
    use EventKind::{RunCompleted, RunFailed, RunHalted, RunPaused, SandboxPrepReady};
    for (log, status, gestures) in [
        (vec![RunFailed], RunStatus::Failed, vec![RESUME, REOPEN]),
        (vec![RunHalted], RunStatus::Halted, vec![RESUME, REOPEN]),
        (
            vec![SandboxPrepReady, RunCompleted],
            RunStatus::Completed,
            vec![REOPEN],
        ),
        (
            vec![SandboxPrepReady, RunPaused],
            RunStatus::Paused,
            vec![RESUME],
        ),
    ] {
        let run = Sandboxed::new(no_docker, &log).await;
        let before = run.events().await.len();
        // Twice: a failed preparation does not hold the next one off.
        for gesture in gestures.iter().chain(&gestures) {
            let (code, body) = run.command(gesture).await;
            assert_eq!(code, StatusCode::INTERNAL_SERVER_ERROR, "{gesture}: {body}");
            let error = body["error"].as_str().unwrap();
            assert!(
                error.starts_with("sandbox container unavailable: "),
                "{error}"
            );
            assert_eq!(run.events().await.len(), before, "{status:?} {gesture}");
            assert_eq!(run.run().await.status, status, "{gesture}");
        }
    }
}

#[tokio::test]
async fn a_granted_gesture_reopens_the_run_then_records_its_container() {
    for (gesture, command) in [(RESUME, "resume_run"), (REOPEN, "reopen_run")] {
        let run = Sandboxed::new(docker, &[EventKind::RunFailed]).await;
        assert_eq!(run.run().await.sandbox_prep, Some(SandboxPrepState::Failed));
        let before = run.events().await.len();
        let (code, body) = run.command(gesture).await;
        assert_eq!(code, StatusCode::OK, "{body}");
        let events = run.events().await;
        assert_eq!(
            events[before].payload.as_ref().unwrap()["command"],
            command,
            "{events:?}"
        );
        assert_eq!(events[before + 1].kind, EventKind::SandboxPrepReady);
        let now = project(&events[..before + 2]).unwrap();
        assert_eq!(now.status, RunStatus::Running);
        assert_eq!(now.sandbox_prep, Some(SandboxPrepState::Ready));
    }
}

#[tokio::test]
async fn a_second_gesture_does_not_start_another_preparation() {
    let run = Sandboxed::new(docker, &[EventKind::RunFailed]).await;
    let before = run.events().await.len();
    let first = run.held(REOPEN).await;
    assert_eq!(run.events().await.len(), before, "nothing written yet");

    for gesture in [REOPEN, RESUME] {
        let (code, body) = run.command(gesture).await;
        assert_eq!(code, StatusCode::CONFLICT, "{body}");
        assert_eq!(body["error"], "sandbox_prep_in_progress", "{body}");
    }
    // The creation's own preparation, ending late, leaves the container alone.
    let abandoned =
        pdo_run::application::sandbox_prep::abandon_prep_if_run_is_terminal(&run.state.run, RUN);
    assert!(abandoned.await);
    assert_eq!(run.events().await.len(), before);

    run.release();
    let (code, body) = first.await.unwrap();
    assert_eq!(code, StatusCode::OK, "{body}");
    let calls = run.docker_calls();
    assert!(!calls.iter().any(|c| c == "rm" || c == "stop"), "{calls:?}");
}

#[tokio::test]
async fn a_run_stopped_while_its_sandbox_was_prepared_stays_stopped() {
    let log = [EventKind::SandboxPrepReady, EventKind::RunPaused];
    let run = Sandboxed::new(docker, &log).await;
    let resume = run.held(RESUME).await;
    run.log(EventKind::RunHalted).await;
    let before = run.events().await.len();
    run.release();
    let (code, body) = resume.await.unwrap();
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"], "run_ended_meanwhile", "{body}");
    assert_eq!(run.events().await.len(), before);
    assert_eq!(run.run().await.status, RunStatus::Halted);
}

#[tokio::test]
async fn a_refused_gesture_stops_the_container_it_started_on_an_ended_run() {
    use EventKind::{RunCompleted, RunFailed, RunPaused, SandboxPrepReady};
    let (shell, manager) = (shell_session_name(RUN), manager_session_name(RUN));
    for (log, gesture, sessions, last_call) in [
        (vec![RunFailed], RESUME, vec![], "stop"),
        (vec![RunFailed], REOPEN, vec![], "stop"),
        (vec![SandboxPrepReady, RunCompleted], REOPEN, vec![], "stop"),
        // Its nodes may still be in it.
        (vec![SandboxPrepReady, RunPaused], RESUME, vec![], "exec"),
        // Someone is in it.
        (vec![RunFailed], RESUME, vec![shell], "exec"),
        (vec![RunFailed], REOPEN, vec![manager], "exec"),
    ] {
        let run = Sandboxed::with_sessions(docker, &log, &sessions).await;
        std::fs::write(run.file("unreachable"), "").unwrap();
        let (code, body) = run.command(gesture).await;
        assert_eq!(code, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
        let calls = run.docker_calls();
        assert_eq!(calls.last().unwrap(), last_call, "{log:?} {sessions:?}");
        assert!(!calls.iter().any(|c| c == "rm"), "kept: {calls:?}");
    }
}

#[tokio::test]
async fn a_run_archived_during_a_preparation_that_fails_leaves_no_container() {
    let run = Sandboxed::new(docker, &[EventKind::RunFailed]).await;
    std::fs::write(run.file("unreachable"), "").unwrap();
    let reopen = run.held(REOPEN).await;
    run.log(EventKind::RunArchived).await;
    run.release();
    let (code, body) = reopen.await.unwrap();
    assert_eq!(code, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while !run.docker_calls().iter().any(|c| c == "rm") {
        assert!(tokio::time::Instant::now() < deadline, "container kept");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// How the seeded `worker` of a Run ended.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Worker {
    /// Interrupted; its harness resumes, its conversation cannot be read.
    Resumable,
    /// Interrupted before it wrote its conversation.
    NeverWritten,
    Failed,
    Completed,
}

impl Worker {
    fn started(self) -> Value {
        match self {
            Self::NeverWritten => json!({
                "node_type": "agent",
                "harness": "claude",
                "session_id": "9d3c3a61-0000-4000-8000-000000000002",
            }),
            _ => json!({ "node_type": "agent", "harness": "opencode" }),
        }
    }

    fn end(self) -> EventKind {
        match self {
            Self::Resumable | Self::NeverWritten => EventKind::NodeInterrupted,
            Self::Failed => EventKind::NodeFailed,
            Self::Completed => EventKind::NodeCompleted,
        }
    }
}

impl Sandboxed {
    /// A Run whose container was ready, whose `worker` started then ended as
    /// said, then what `end` says. Its worktree is there.
    async fn worked(
        docker: impl Fn(&Path) -> String,
        worker: Worker,
        end: Option<EventKind>,
    ) -> Self {
        let run = Self::new(docker, &[EventKind::SandboxPrepReady]).await;
        write_pipeline_with_consumer(run.root.path(), "p");
        std::fs::create_dir_all(run.worktree()).unwrap();
        for (kind, payload) in [
            (EventKind::NodeStarted, Some(worker.started())),
            (worker.end(), None),
        ] {
            run.append(kind, Some("worker"), payload).await;
        }
        if let Some(end) = end {
            run.log(end).await;
        }
        run
    }

    async fn append(&self, kind: EventKind, node: Option<&str>, payload: Option<Value>) {
        let event = seed_event(RUN, kind, node, node.map(|_| 1), payload);
        append_event(&self.state, &event).await.unwrap();
    }

    fn worktree(&self) -> PathBuf {
        worktree_dir_for_run(self.root.path(), RUN)
    }

    /// What was written after `before` events: each command, and the kinds.
    async fn written(&self, before: usize) -> Vec<String> {
        let said = |e: &Event| match e.kind {
            EventKind::CommandIssued => e.payload.as_ref().unwrap()["command"].clone(),
            ref kind => format!("{kind:?}").into(),
        };
        let events = self.events().await;
        let said = events[before..].iter().map(said);
        said.map(|v| v.as_str().unwrap().to_string()).collect()
    }

    fn created(&self) -> Vec<String> {
        self.tmux.created.lock().unwrap().clone()
    }

    /// Every file under the Run's artifacts.
    fn artifacts(&self) -> Vec<PathBuf> {
        fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                match entry.path() {
                    path if path.is_dir() => walk(&path, found),
                    path => found.push(path),
                }
            }
        }
        let mut found = Vec::new();
        walk(&self.worktree().join(".pdo/artifacts"), &mut found);
        found
    }

    fn container_up(&self) -> bool {
        self.file("up").exists()
    }
}

fn is_unavailable((code, body): &(StatusCode, Value)) -> bool {
    *code == StatusCode::INTERNAL_SERVER_ERROR
        && body["error"]
            .as_str()
            .is_some_and(|e| e.starts_with("sandbox container unavailable: "))
}

/// The gestures on a node that drive an ended Run again: their path, their
/// body, how `worker` ended, what they end up writing.
const ON_A_NODE: [(&str, &str, Worker, &str); 7] = [
    ("nodes/worker/retry", "", Worker::Resumable, "NodeStarted"),
    ("nodes/worker/start", "", Worker::Resumable, "NodeStarted"),
    (
        "commands",
        r#"{"kind":"start_node","node_id":"worker","overrides":{"task":"x"}}"#,
        Worker::Resumable,
        "NodeStarted",
    ),
    (
        "commands",
        r#"{"kind":"restart_node","node_id":"worker","iter":1}"#,
        Worker::Resumable,
        "NodeStarted",
    ),
    (
        "commands",
        r#"{"kind":"skip_node","node_id":"worker","iter":1,"overrides":{"result":"x"}}"#,
        Worker::Resumable,
        "NodeCompleted",
    ),
    (
        "commands",
        r#"{"kind":"recover_node","node_id":"worker","iter":1}"#,
        Worker::Resumable,
        "NodeStarted",
    ),
    (
        "commands",
        r#"{"kind":"recover_node","node_id":"worker","iter":1}"#,
        Worker::NeverWritten,
        "NodeStarted",
    ),
];

#[tokio::test]
async fn the_manager_of_an_ended_run_starts_in_its_container_brought_up() {
    use EventKind::{RunCompleted, RunFailed, RunHalted};
    for (end, status) in [
        (RunCompleted, RunStatus::Completed),
        (RunFailed, RunStatus::Failed),
        (RunHalted, RunStatus::Halted),
    ] {
        let run = Sandboxed::worked(stopped_docker, Worker::Completed, Some(end)).await;
        let before = run.events().await.len();
        let start = run.held_at(MANAGER, "").await;
        assert_eq!(run.created(), Vec::<String>::new(), "container still down");
        assert_eq!(run.events().await.len(), before, "nothing written yet");
        run.release();
        let (code, body) = start.await.unwrap();
        assert_eq!(code, StatusCode::OK, "{body}");
        assert_eq!(body["created"], true, "{body}");
        assert!(run.docker_calls().contains(&"start".to_string()));
        assert!(run.container_up(), "left up: its Manager is in it");
        assert_eq!(run.created(), [manager_session_name(RUN)]);
        assert_eq!(run.written(before).await, ["ManagerStarted"]);
        assert_eq!(run.run().await.status, status);

        // It already runs: Docker is not asked again.
        let calls = run.docker_calls().len();
        let (code, body) = run.start_manager().await;
        assert_eq!((code, &body["created"]), (StatusCode::OK, &json!(false)));
        assert_eq!(run.docker_calls().len(), calls);
    }
}

/// Start manager brought the container up for it alone: Stop manager puts it
/// down again, unless something else still needs it.
#[tokio::test]
async fn stopping_the_manager_of_an_ended_run_stops_its_container() {
    let end = Some(EventKind::RunCompleted);
    let run = Sandboxed::worked(stopped_docker, Worker::Completed, end.clone()).await;
    // Twice: the container a stop put down comes up again with the Manager.
    for _ in 0..2 {
        let (code, body) = run.start_manager().await;
        assert_eq!(code, StatusCode::OK, "{body}");
        assert!(run.container_up());
        let before = run.events().await.len();
        let (code, body) = send(&run.state, STOP_MANAGER, "").await;
        assert_eq!(code, StatusCode::OK, "{body}");
        assert_eq!(body["stopped"], true, "{body}");
        assert!(!run.container_up(), "{:?}", run.docker_calls());
        assert_eq!(run.written(before).await, ["ManagerStopped"]);
        assert_eq!(run.run().await.status, RunStatus::Completed);
    }
    assert!(!run.docker_calls().contains(&"rm".to_string()), "kept");

    // Its Manager left by itself: nothing to stop but the container.
    let (code, body) = run.start_manager().await;
    assert_eq!(code, StatusCode::OK, "{body}");
    run.tmux.sessions.lock().unwrap().clear();
    let (code, body) = send(&run.state, STOP_MANAGER, "").await;
    assert_eq!((code, &body["stopped"]), (StatusCode::OK, &json!(false)));
    assert!(!run.container_up(), "{:?}", run.docker_calls());

    // The user's shell is in it.
    let run = Sandboxed::worked(stopped_docker, Worker::Completed, end).await;
    let (code, body) = run.start_manager().await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let shell = shell_session_name(RUN);
    run.tmux.sessions.lock().unwrap().extend([shell]);
    let (code, body) = send(&run.state, STOP_MANAGER, "").await;
    assert_eq!((code, &body["stopped"]), (StatusCode::OK, &json!(true)));
    assert!(run.container_up(), "{:?}", run.docker_calls());
}

#[tokio::test]
async fn stopping_the_manager_leaves_a_container_in_use_alone() {
    // A live Run: its nodes are in it.
    let run = Sandboxed::worked(stopped_docker, Worker::Completed, None).await;
    let manager = manager_session_name(RUN);
    run.tmux.sessions.lock().unwrap().extend([manager]);
    let (code, body) = send(&run.state, STOP_MANAGER, "").await;
    assert_eq!((code, &body["stopped"]), (StatusCode::OK, &json!(true)));
    assert_eq!(run.docker_calls(), Vec::<String>::new());

    // A gesture is bringing it up: the container is that gesture's.
    let end = Some(EventKind::RunHalted);
    let run = Sandboxed::worked(stopped_docker, Worker::Resumable, end).await;
    let reopen = run.held(REOPEN).await;
    let (code, body) = send(&run.state, STOP_MANAGER, "").await;
    assert_eq!((code, &body["stopped"]), (StatusCode::OK, &json!(false)));
    run.release();
    let (code, body) = reopen.await.unwrap();
    assert_eq!(code, StatusCode::OK, "{body}");
    assert!(run.container_up(), "{:?}", run.docker_calls());
}

#[tokio::test]
async fn a_manager_its_sandbox_refuses_is_not_started() {
    let end = Some(EventKind::RunCompleted);
    let run = Sandboxed::worked(no_docker, Worker::Completed, end.clone()).await;
    let before = run.events().await.len();
    for _ in 0..2 {
        let answer = run.start_manager().await;
        assert!(is_unavailable(&answer), "{answer:?}");
    }
    assert_eq!(run.written(before).await, Vec::<String>::new());
    assert_eq!(run.created(), Vec::<String>::new());

    // Up, but it does not reach the daemon: stopped again, not removed.
    let run = Sandboxed::worked(stopped_docker, Worker::Completed, end).await;
    std::fs::write(run.file("unreachable"), "").unwrap();
    let answer = run.start_manager().await;
    assert!(is_unavailable(&answer), "{answer:?}");
    let calls = run.docker_calls();
    assert!(calls.contains(&"start".to_string()), "{calls:?}");
    assert_eq!(calls.last().unwrap(), "stop", "{calls:?}");
    assert!(!calls.contains(&"rm".to_string()), "{calls:?}");
    assert_eq!(run.created(), Vec::<String>::new());
}

#[tokio::test]
async fn a_gesture_waits_for_the_preparation_another_one_started() {
    let end = Some(EventKind::RunHalted);
    let run = Sandboxed::worked(stopped_docker, Worker::Resumable, end).await;
    let reopen = run.held(REOPEN).await;
    for path in [MANAGER, "nodes/worker/retry", "nodes/worker/start"] {
        let (code, body) = send(&run.state, path, "").await;
        assert_eq!(code, StatusCode::CONFLICT, "{path}: {body}");
        assert_eq!(body["error"], "sandbox_prep_in_progress", "{path}: {body}");
    }
    assert_eq!(run.created(), Vec::<String>::new());
    run.release();
    let (code, body) = reopen.await.unwrap();
    assert_eq!(code, StatusCode::OK, "{body}");
    let calls = run.docker_calls();
    let starts = calls.iter().filter(|c| *c == "start").count();
    assert_eq!(starts, 1, "one preparation: {calls:?}");
}

#[tokio::test]
async fn the_manager_of_a_run_being_prepared_waits_for_its_container() {
    let run = Sandboxed::new(stopped_docker, &[]).await;
    std::fs::create_dir_all(run.worktree()).unwrap();
    let before = run.events().await.len();
    let (code, body) = run.start_manager().await;
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
    let error = body["error"].as_str().unwrap();
    assert!(error.contains("still in progress"), "{error}");
    assert_eq!(run.docker_calls(), Vec::<String>::new());
    assert_eq!(run.written(before).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_gesture_on_a_node_of_an_ended_run_brings_the_container_up_first() {
    for (path, body, worker, wrote) in ON_A_NODE {
        let end = Some(EventKind::RunHalted);
        let run = Sandboxed::worked(stopped_docker, worker, end).await;
        let before = run.events().await.len();
        let gesture = run.held_at(path, body).await;
        assert_eq!(run.events().await.len(), before, "{path} {body}: written");
        assert_eq!(run.created(), Vec::<String>::new(), "{path} {body}");
        assert_eq!(run.artifacts(), Vec::<PathBuf>::new(), "{path} {body}");
        run.release();
        let (code, answer) = gesture.await.unwrap();
        assert_eq!(code, StatusCode::OK, "{path} {body}: {answer}");
        assert!(run.container_up(), "{path} {body}");
        let written = run.written(before).await;
        assert_eq!(written[0], "reopen_run", "{path} {body}: {written:?}");
        assert!(written.iter().any(|w| w == wrote), "{body}: {written:?}");
        let launched = !run.created().is_empty();
        assert!(launched, "{path} {body}: a session is up");
    }
}

#[tokio::test]
async fn a_gesture_on_a_node_its_sandbox_refuses_writes_nothing() {
    for (path, body, worker, _) in ON_A_NODE {
        let end = Some(EventKind::RunHalted);
        let run = Sandboxed::worked(no_docker, worker, end).await;
        let before = run.events().await.len();
        for _ in 0..2 {
            let answer = send(&run.state, path, body).await;
            assert!(is_unavailable(&answer), "{path} {body}: {answer:?}");
        }
        assert_eq!(run.written(before).await, Vec::<String>::new(), "{body}");
        assert_eq!(run.run().await.status, RunStatus::Halted, "{path} {body}");
        assert_eq!(run.artifacts(), Vec::<PathBuf>::new(), "{path} {body}");
        assert_eq!(run.created(), Vec::<String>::new(), "{path} {body}");
    }
}

/// The commands that re-open an ended Run without starting a node themselves:
/// the pipeline each needs (`None`: worker, then consumer).
const ON_THE_RUN: [(Option<&str>, &str); 8] = [
    (
        None,
        r#"{"kind":"mark_node_done","node_id":"worker","iter":1}"#,
    ),
    (
        None,
        r#"{"kind":"inject_artifact","path":"worker/iter-1/note/output.md","content":"x"}"#,
    ),
    (
        None,
        r#"{"kind":"force_route","from":"worker","target":"consumer"}"#,
    ),
    (
        Some(ADR25_LEGACY_YAML),
        r#"{"kind":"extend_cycle","node_id":"planner","additional_iter":1}"#,
    ),
    (
        Some(ADR25_LOOP_YAML),
        r#"{"kind":"bump_region","region_id":"review_loop","additional_iter":1}"#,
    ),
    (
        Some(ADR25_LOOP_YAML),
        r#"{"kind":"end_region","region_id":"review_loop"}"#,
    ),
    (
        Some(ADR25_LOOP_YAML),
        r#"{"kind":"set_region_max_iter","region_id":"review_loop","max_iter":8}"#,
    ),
    (
        Some(ADR25_LOOP_YAML),
        r#"{"kind":"set_region_max_cost","region_id":"review_loop","max_cost_usd":5}"#,
    ),
];

/// A failed Run over `yaml`, the result of its failed `worker` on disk.
async fn failed_over(docker: impl Fn(&Path) -> String, yaml: Option<&str>) -> Sandboxed {
    let end = Some(EventKind::RunFailed);
    let run = Sandboxed::worked(docker, Worker::Failed, end).await;
    if let Some(yaml) = yaml {
        let pipeline = run.file(".pdo/pipelines/p.yaml");
        std::fs::write(pipeline, yaml).unwrap();
    }
    write_artifact_for(run.root.path(), RUN, "worker", "result", "by hand");
    run
}

#[tokio::test]
async fn a_command_that_reopens_an_ended_run_brings_its_container_up_first() {
    for (yaml, body) in ON_THE_RUN {
        let run = failed_over(stopped_docker, yaml).await;
        let (before, files) = (run.events().await.len(), run.artifacts());
        let command = run.held(body).await;
        assert_eq!(run.events().await.len(), before, "{body}: written");
        assert_eq!(run.artifacts(), files, "{body}");
        run.release();
        let (code, answer) = command.await.unwrap();
        assert_eq!(code, StatusCode::OK, "{body}: {answer}");
        assert!(run.docker_calls().contains(&"start".into()), "{body}");
        let written = run.written(before).await;
        let reopened = |w: &String| w == "reopen_run" || w == "resume_run";
        assert!(written.iter().any(reopened), "{body}: {written:?}");
    }
}

#[tokio::test]
async fn a_command_its_sandbox_refuses_leaves_the_run_ended() {
    for (yaml, body) in ON_THE_RUN {
        let run = failed_over(no_docker, yaml).await;
        let (before, files) = (run.events().await.len(), run.artifacts());
        for _ in 0..2 {
            let answer = run.command(body).await;
            assert!(is_unavailable(&answer), "{body}: {answer:?}");
        }
        assert_eq!(run.written(before).await, Vec::<String>::new(), "{body}");
        assert_eq!(run.run().await.status, RunStatus::Failed, "{body}");
        assert_eq!(run.artifacts(), files, "{body}");
    }
}

/// A Retry holds back what advances its Run: the next one does not wait for it.
#[tokio::test]
async fn a_second_retry_does_not_wait_for_the_container_of_the_first() {
    let end = Some(EventKind::RunHalted);
    let run = Sandboxed::worked(stopped_docker, Worker::Resumable, end).await;
    let first = run.held_at("nodes/worker/retry", "").await;
    let second = send(&run.state, "nodes/worker/retry", "");
    let second = tokio::time::timeout(Duration::from_secs(10), second).await;
    let (code, body) = second.expect("answered while the first prepares");
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"], "sandbox_prep_in_progress", "{body}");
    run.release();
    let (code, body) = first.await.unwrap();
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(run.created().len(), 1, "launched once");
}

/// A Run whose preparation never succeeded: the gesture that prepared its
/// container says so, or nothing it launches could start.
#[tokio::test]
async fn a_command_records_the_container_a_failed_preparation_lacked() {
    let run = Sandboxed::new(stopped_docker, &[EventKind::RunFailed]).await;
    write_pipeline_with_consumer(run.root.path(), "p");
    let before = run.events().await.len();
    let (code, body) = run
        .command(r#"{"kind":"skip_node","node_id":"worker","iter":1}"#)
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let written = run.written(before).await;
    assert_eq!(written[..2], ["reopen_run", "SandboxPrepReady"]);
}

/// The Run a first Retry left waiting for its user has not ended, but its
/// container is still down.
#[tokio::test]
async fn a_retry_on_a_run_parked_by_a_dead_session_brings_its_container_up() {
    let run = Sandboxed::worked(stopped_docker, Worker::Completed, None).await;
    run.append(EventKind::NodeStarted, Some("consumer"), None)
        .await;
    let died = json!({ "reason": "session_died: its session is gone" });
    run.append(EventKind::NodeInterrupted, Some("consumer"), Some(died))
        .await;
    assert_eq!(run.run().await.status, RunStatus::AwaitingUser);
    let (code, body) = send(&run.state, "nodes/consumer/retry", "").await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert!(run.container_up());
}

#[tokio::test]
async fn a_gesture_refused_once_the_container_is_up_stops_it_again() {
    let recover = r#"{"kind":"recover_node","node_id":"worker","iter":1}"#;
    for (path, body, error) in [
        ("nodes/worker/start", "", "session cap reached"),
        ("commands", recover, "session_cap_reached"),
    ] {
        let end = Some(EventKind::RunHalted);
        let run = Sandboxed::worked(stopped_docker, Worker::Resumable, end).await;
        saturate_session_cap(&run.state).await;
        let before = run.events().await.len();
        // Twice: the refused gesture does not hold the next one off.
        for _ in 0..2 {
            let (code, answer) = send(&run.state, path, body).await;
            assert_eq!(code, StatusCode::CONFLICT, "{path}: {answer}");
            assert_eq!(answer["error"], error, "{path}: {answer}");
            let calls = run.docker_calls();
            assert!(calls.contains(&"start".to_string()), "{path}: {calls:?}");
            assert!(!run.container_up(), "{path}: {calls:?}");
        }
        assert_eq!(run.written(before).await, Vec::<String>::new(), "{path}");
        assert_eq!(run.run().await.status, RunStatus::Halted, "{path}");
    }
}

/// The user leaves while the container comes up: nobody is left to use it.
#[tokio::test]
async fn a_gesture_given_up_leaves_no_container_up() {
    let end = Some(EventKind::RunHalted);
    let run = Sandboxed::worked(stopped_docker, Worker::Resumable, end).await;
    let gesture = run.held_at("nodes/worker/retry", "").await;
    gesture.abort();
    assert!(gesture.await.unwrap_err().is_cancelled());
    run.release();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while !run.docker_calls().iter().any(|c| c == "stop") {
        assert!(tokio::time::Instant::now() < deadline, "container kept");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(run.run().await.status, RunStatus::Halted);
}

#[tokio::test]
async fn a_gesture_refused_as_before_does_not_ask_docker() {
    let restart = r#"{"kind":"restart_node","node_id":"worker","iter":1}"#;
    let skip = r#"{"kind":"skip_node","node_id":"worker","iter":1}"#;
    for (body, code, field, value) in [
        (
            restart,
            StatusCode::CONFLICT,
            "error",
            json!("restart_refused"),
        ),
        (skip, StatusCode::OK, "noop", json!(true)),
    ] {
        let end = Some(EventKind::RunCompleted);
        let run = Sandboxed::worked(stopped_docker, Worker::Completed, end).await;
        let before = run.events().await.len();
        let (got, answer) = run.command(body).await;
        assert_eq!((got, &answer[field]), (code, &value), "{answer}");
        assert_eq!(run.docker_calls(), Vec::<String>::new(), "{body}");
        assert_eq!(run.written(before).await, Vec::<String>::new(), "{body}");
    }
}

#[tokio::test]
async fn a_skip_its_gate_refuses_leaves_the_run_ended() {
    let run = Sandboxed::worked(stopped_docker, Worker::Completed, None).await;
    run.append(EventKind::NodeStarted, Some("consumer"), None)
        .await;
    run.append(EventKind::NodeStale, Some("consumer"), None)
        .await;
    run.log(EventKind::RunHalted).await;
    let before = run.events().await.len();
    let (code, body) = run
        .command(r#"{"kind":"skip_node","node_id":"consumer","iter":1}"#)
        .await;
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
    assert_eq!(run.written(before).await, Vec::<String>::new());
    assert_eq!(run.run().await.status, RunStatus::Halted);
    assert_eq!(run.docker_calls(), Vec::<String>::new());
}

/// A live Run keeps its container: its nodes' gestures do not prepare it.
#[tokio::test]
async fn a_gesture_on_a_live_run_prepares_nothing() {
    let restart = r#"{"kind":"restart_node","node_id":"consumer","iter":1}"#;
    for (path, body) in [
        ("nodes/consumer/retry", ""),
        ("nodes/consumer/start", ""),
        ("commands", restart),
    ] {
        let run = Sandboxed::worked(docker, Worker::Completed, None).await;
        let (code, answer) = send(&run.state, path, body).await;
        assert_eq!(code, StatusCode::OK, "{path}: {answer}");
        let calls = run.docker_calls();
        let prepared = |c: &String| c == "container" || c == "start";
        assert!(!calls.iter().any(prepared), "{path}: {calls:?}");
    }
}
