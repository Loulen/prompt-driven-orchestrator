//! A node lost with its provided Runner, relaunched by that Runner's provider
//! (`Runs::relaunch_node`), against the end of its Run: a Run that ended, or
//! ends while the relaunch is under way, stays ended (CORE-732). Only a person
//! reopens it (ADR-0009).

use std::sync::Arc;
use std::time::Duration;

use pdo_extension_api::{
    NodeRelaunch, RelaunchMechanism, SetAsideRefusal, RELAUNCH_NOT_INTERRUPTED, RELAUNCH_REFUSED,
};
use pdo_kernel::Actor;
use pdo_run::application::node::reattach::{reattach_node_session, Reentry};
use pdo_run::application::ports::EventStore;
use pdo_run::application::reopen::{IssuedCommand, OnEndedRun};
use pdo_run::application::retry_node::RetryNode;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};
use pdo_session::domain::pane::ReattachOutcome;
use tokio::task::JoinHandle;

use crate::end_race::{assert_cancelled, cancel_run, command, send};
use crate::fakes::*;

/// The relay Run `r1`, its `worker` interrupted by the loss of its Runner.
async fn lost() -> World {
    let w = world();
    seed_relay(&w, "r1").await;
    let started = event("r1", EventKind::NodeStarted, Some("worker"));
    let mut interrupted = event("r1", EventKind::NodeInterrupted, Some("worker"));
    interrupted.payload = Some(serde_json::json!({
        "reason_code": "runner_lost",
        "reason": "runner_lost: the Runner r1 was declared lost",
    }));
    for event in [started, interrupted] {
        w.runs.append_event().execute(&event).await.unwrap();
    }
    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::AwaitingUser);
    assert_eq!(run.nodes["worker"].status, NodeStatus::Interrupted);
    w
}

type Relaunched = Result<RelaunchMechanism, SetAsideRefusal>;

async fn relaunched(w: &World) -> Relaunched {
    let asked = NodeRelaunch::new("r1", "worker", "its Runner restarted");
    w.runs.relaunch_node(&asked).await
}

/// Ask the relaunch, and let it go as far as it can.
async fn relaunching(w: &World) -> JoinHandle<Relaunched> {
    let runs = w.runs.clone();
    let asked = tokio::spawn(async move {
        let asked = NodeRelaunch::new("r1", "worker", "its Runner restarted");
        runs.relaunch_node(&asked).await
    });
    settle().await;
    asked
}

fn assert_nothing_started_again(w: &World) {
    let log = kinds(w, "r1");
    let starts = log.iter().filter(|k| **k == EventKind::NodeStarted).count();
    assert_eq!(starts, 1, "{log:?}");
    for kind in [EventKind::CommandIssued, EventKind::NodeInvalidated] {
        assert!(!log.contains(&kind), "{log:?}");
    }
}

#[tokio::test]
async fn a_provider_relaunches_nothing_in_a_run_that_ended() {
    for (end, status) in [
        (EventKind::RunHalted, "Halted"),
        (EventKind::RunFailed, "Failed"),
        (EventKind::RunCompleted, "Completed"),
        (EventKind::RunSkipped, "Skipped"),
    ] {
        let w = lost().await;
        w.store.append(&event("r1", end, None)).await.unwrap();
        let before = kinds(&w, "r1");
        assert_eq!(format!("{:?}", state(&w, "r1").status), status);

        let refusal = relaunched(&w).await.unwrap_err();

        assert_eq!(refusal.code, RELAUNCH_REFUSED);
        assert_eq!(refusal.node_id.as_deref(), Some("worker"));
        assert!(refusal.reason.contains(status), "{}", refusal.reason);
        assert!(refusal.reason.contains("person"), "{}", refusal.reason);
        assert_eq!(kinds(&w, "r1"), before, "a refused relaunch wrote");
    }
}

#[tokio::test]
async fn a_provider_relaunches_a_node_of_a_run_parked_by_the_loss() {
    let w = lost().await;
    assert_eq!(relaunched(&w).await, Ok(RelaunchMechanism::Restarted));
    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::Running);
    assert_eq!(run.nodes["worker"].status, NodeStatus::Running);
}

#[tokio::test]
async fn a_node_that_was_not_lost_says_so_whatever_its_run() {
    let w = world();
    seed_relay(&w, "r1").await;
    let started = event("r1", EventKind::NodeStarted, Some("worker"));
    w.runs.append_event().execute(&started).await.unwrap();
    command(&w, cancel_run()).await;
    let refusal = relaunched(&w).await.unwrap_err();
    assert_eq!(refusal.code, RELAUNCH_NOT_INTERRUPTED);
}

/// The relaunch has just been written as asked when the Run is cancelled.
#[tokio::test]
async fn a_run_cancelled_once_its_relaunch_is_asked_stays_cancelled() {
    let w = lost().await;
    let asked = pause_after(&w, EventKind::NodeRelaunchAsked);
    let relaunch = relaunching(&w).await;
    command(&w, cancel_run()).await;
    asked.go.notify_one();

    let refusal = relaunch.await.unwrap().unwrap_err();
    settle().await;
    assert_eq!(refusal.code, RELAUNCH_REFUSED);
    assert!(refusal.reason.contains("Halted"), "{}", refusal.reason);
    assert_cancelled(&w);
    assert_nothing_started_again(&w);
}

/// The relaunch is about to reopen the Run when the cancel pauses it: it reads
/// the Run again, with its end held back.
#[tokio::test]
async fn a_run_cancelled_as_its_relaunch_reopens_it_stays_cancelled() {
    let w = lost().await;
    let admission = w.runs.admission_lock().lock().await;
    let relaunch = relaunching(&w).await;
    let cancel = send(&w, cancel_run()).await;
    drop(admission);

    let refusal = relaunch.await.unwrap().unwrap_err();
    assert_eq!(cancel.await.unwrap().0, 200);
    settle().await;
    assert_eq!(refusal.code, RELAUNCH_REFUSED);
    assert_cancelled(&w);
    assert_nothing_started_again(&w);
}

/// The pause of a cancel is in the log, its lock still held: the paused Run
/// refuses the relaunch before it takes any lock (the test above and the
/// resume below reach them).
#[tokio::test]
async fn a_relaunch_during_the_pause_of_a_cancel_is_refused_without_a_deadlock() {
    let w = lost().await;
    let paused = pause_after(&w, EventKind::RunPaused);
    let cancel = send(&w, cancel_run()).await;
    let relaunch = relaunching(&w).await;
    paused.go.notify_one();

    let both = async { (relaunch.await.unwrap(), cancel.await.unwrap()) };
    let (relaunched, cancelled) = tokio::time::timeout(Duration::from_secs(10), both)
        .await
        .expect("a deadlock");
    settle().await;
    assert_eq!(relaunched.unwrap_err().code, RELAUNCH_REFUSED);
    assert_eq!(cancelled.0, 200);
    assert_cancelled(&w);
    assert_nothing_started_again(&w);
}

#[tokio::test]
async fn a_person_still_reopens_a_cancelled_run() {
    let w = lost().await;
    command(&w, cancel_run()).await;
    relaunched(&w).await.unwrap_err();

    let retry = RetryNode {
        run_id: "r1".into(),
        node_id: "worker".into(),
        iter: None,
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
    assert_eq!(answer.status(), 200);
    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::Running);
    assert_eq!(run.nodes["worker"].status, NodeStatus::Running);
}

/// The next writer of an event of `kind` stops right after it.
fn pause_after(w: &World, kind: EventKind) -> Arc<Pause> {
    let pause = Arc::new(Pause {
        kind,
        reached: Default::default(),
        go: Default::default(),
    });
    *w.store.pause.lock().unwrap() = Some(pause.clone());
    pause
}

/// Resume the session of `worker` in place, decided on the Run as parked, for
/// a command that does `on_ended` to a Run that ended.
fn resuming(w: &World, on_ended: OnEndedRun) -> JoinHandle<ReattachOutcome> {
    let (runs, parked) = (w.runs.clone(), state(w, "r1"));
    let events = w.store.events.lock().unwrap().clone();
    let repo = w.repo.path().to_path_buf();
    std::fs::create_dir_all(worktree(w, "r1")).unwrap();
    let mut audit = event("r1", EventKind::CommandIssued, Some("worker"));
    audit.payload = Some(serde_json::json!({ "command": "recover_node" }));
    let issued = IssuedCommand {
        event: audit,
        on_ended,
    };
    tokio::spawn(async move {
        reattach_node_session(
            &runs,
            &events,
            &parked,
            &repo,
            "r1",
            "worker",
            1,
            "pdo-r1-worker-iter-1",
            None,
            Reentry::NewTentative,
            None,
            Some(issued),
        )
        .await
    })
}

/// The resume holds the admission lock when it writes: it reads the Run again
/// there, and waits for the pause of a cancel without a deadlock.
#[tokio::test]
async fn a_run_cancelled_as_its_node_resumes_is_reopened_by_a_person_only() {
    let w = lost().await;
    let paused = pause_after(&w, EventKind::RunPaused);
    let cancel = send(&w, cancel_run()).await;
    let resume = resuming(&w, OnEndedRun::Refuse);
    settle().await;
    paused.go.notify_one();

    let both = async { (resume.await.unwrap(), cancel.await.unwrap()) };
    let (resumed, cancelled) = tokio::time::timeout(Duration::from_secs(10), both)
        .await
        .expect("a deadlock");
    let ReattachOutcome::TraceRefused { error } = resumed else {
        panic!("{resumed:?}");
    };
    assert!(error.contains("run r1 is Paused"), "{error}");
    assert_eq!(cancelled.0, 200);
    assert_cancelled(&w);
    assert_nothing_started_again(&w);

    let by_a_person = resuming(&w, OnEndedRun::Reopen).await.unwrap();
    assert_eq!(by_a_person, ReattachOutcome::Resumed);
    assert_eq!(state(&w, "r1").status, RunStatus::Running);
}
