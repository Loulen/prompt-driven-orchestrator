//! A resume and a reopen bring the container of a sandboxed Run up before they
//! write anything: a preparation that fails leaves the Run as it was.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use pretty_assertions::assert_eq;
use serde_json::Value;

use crate::harness::event_log::{project, Event, EventKind, RunState, RunStatus, SandboxPrepState};
use crate::harness::*;
use crate::helpers::*;

const RUN: &str = "sandboxed";
const RESUME: &str = r#"{"kind":"resume_run"}"#;
const REOPEN: &str = r#"{"kind":"reopen_run"}"#;

/// A docker whose containers are always up. While `hold` exists in `dir`, it
/// says it was called (`called`) and waits.
fn docker(dir: &Path) -> String {
    let bin = dir.join("docker");
    let at = dir.display();
    let script = format!(
        "#!/usr/bin/env bash\n\
         echo \"$1\" >> '{at}/calls'\n\
         while [ -f '{at}/hold' ]; do touch '{at}/called'; sleep 0.05; done\n\
         case \"$1\" in container) printf 'true' ;; esac\n"
    );
    std::fs::write(&bin, script).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin.display().to_string()
}

struct Sandboxed {
    state: Arc<TestState>,
    root: tempfile::TempDir,
}

impl Sandboxed {
    /// A Run whose sandbox preparation started, then what `log` says.
    async fn new(docker: impl Fn(&Path) -> String, log: &[EventKind]) -> Self {
        let root = tempfile::tempdir().unwrap();
        write_test_pipeline(root.path(), "p");
        let state = test_state_with_dir_and_docker(root.path(), Some(docker(root.path()))).await;
        seed_sandboxed_run_mid_prep(&state, RUN, "p").await;
        let run = Self { state, root };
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
        let (status, _, answer) = command_triplet(&self.state, RUN, body).await;
        (status, serde_json::from_str(&answer).unwrap())
    }

    /// `body` sent apart, its preparation held: answered once `release`d.
    async fn held(&self, body: &'static str) -> tokio::task::JoinHandle<(StatusCode, Value)> {
        std::fs::write(self.file("hold"), "").unwrap();
        let state = self.state.clone();
        let answer = tokio::spawn(async move {
            let (status, _, answer) = command_triplet(&state, RUN, body).await;
            (status, serde_json::from_str(&answer).unwrap())
        });
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while !self.file("called").exists() {
            assert!(tokio::time::Instant::now() < deadline, "docker not called");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        answer
    }

    fn release(&self) {
        std::fs::remove_file(self.file("hold")).unwrap();
    }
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
    let calls = std::fs::read_to_string(run.file("calls")).unwrap();
    assert!(!calls.lines().any(|call| call == "rm"), "{calls}");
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
