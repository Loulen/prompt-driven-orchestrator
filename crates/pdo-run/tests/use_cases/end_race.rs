//! The normal end of a Run against what comes at the same moment: a cancel, a
//! pause, a park of its routing. The end is decided on the log as it is when it
//! is written, and the first of the two wins (CORE-678).
//!
//! No timing window: the test holds the admission lock, under which an end is
//! decided and written, or the event on its way into the log.

use std::sync::Arc;
use std::time::Duration;

use axum::response::Response;
use pdo_kernel::Actor;
use pdo_run::application::commands::RunCommandRequest;
use pdo_run::application::events::append_event;
use pdo_run::application::scheduler::advance::{
    advance_run, maybe_complete_run, should_complete_run,
};
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};
use tokio::task::JoinHandle;

use crate::fakes::*;
use crate::halt_at_end::{complete, ends, hold};

pub const A_THEN_B: &str = r#"name: a-then-b
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: a, name: A, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: b, name: B, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: a, port: task } }
  - { source: { node: a, port: out }, target: { node: b, port: task } }
  - { source: { node: b, port: out }, target: { node: end, port: result } }
"#;

/// `A_THEN_B`, its edge into `End` carrying a `reason:`: the Run ends halted.
pub fn a_then_b_with_a_reason() -> String {
    A_THEN_B.replace(
        "target: { node: end, port: result } }",
        "target: { node: end, port: result }, reason: \"b says stop\" }",
    )
}

/// `a` loops on itself, one lap at most and no exit, beside `c → end`.
const LOOP_BESIDE_C: &str = r#"name: loop-beside-c
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: a, name: A, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: c, name: C, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: a, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: c, port: task } }
  - { source: { node: a, port: out }, target: { node: a, port: task }, when: { verdict: { eq: FAIL } } }
  - { source: { node: c, port: out }, target: { node: end, port: result } }
loops:
  - { id: work_loop, kind: bounded, members: [a], max_iter: 1 }
"#;

const FAIL: &str = "---\nverdict: FAIL\n---\n";

async fn launched(yaml: &str) -> World {
    let w = world();
    seed_frozen(&w, "r1", yaml).await;
    advance_run(&w.runs, "r1").await;
    w
}

/// The Run `r1` of `yaml`, `b` at work.
pub async fn b_at_work(yaml: &str) -> World {
    let w = launched(yaml).await;
    complete(&w, "a", "done\n").await;
    settle().await;
    assert_eq!(state(&w, "r1").nodes["b"].status, NodeStatus::Running);
    w
}

/// Send the command `kind`, and let it go as far as it can.
pub async fn send(w: &World, json: serde_json::Value) -> JoinHandle<(u16, serde_json::Value)> {
    let request: RunCommandRequest = serde_json::from_value(json).unwrap();
    let runs = w.runs.clone();
    let sent = tokio::spawn(async move {
        let answer = runs.run_command(&Actor::LocalOperator, "r1".into(), request);
        read(answer.await).await
    });
    settle().await;
    sent
}

pub async fn command(w: &World, json: serde_json::Value) -> serde_json::Value {
    let (status, body) = send(w, json).await.await.unwrap();
    assert_eq!(status, 200, "{body}");
    settle().await;
    body
}

async fn read(answer: Response) -> (u16, serde_json::Value) {
    let status = answer.status().as_u16();
    let body = axum::body::to_bytes(answer.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

pub fn cancel_run() -> serde_json::Value {
    serde_json::json!({ "kind": "cancel_run" })
}

pub fn pause_run() -> serde_json::Value {
    serde_json::json!({ "kind": "pause_run" })
}

/// Each of the two ends `b` may lead to: its pipeline, the event, the status.
fn both_ends() -> [(String, EventKind, RunStatus); 2] {
    [
        (
            A_THEN_B.to_string(),
            EventKind::RunCompleted,
            RunStatus::Completed,
        ),
        (
            a_then_b_with_a_reason(),
            EventKind::RunHalted,
            RunStatus::Halted,
        ),
    ]
}

pub fn assert_cancelled(w: &World) {
    let run = state(w, "r1");
    assert_eq!(run.status, RunStatus::Halted, "{:?}", kinds(w, "r1"));
    assert_eq!(run.failure_reason.as_deref(), Some("cancelled"));
    assert_eq!(ends(w), vec![EventKind::RunHalted], "{:?}", kinds(w, "r1"));
}

/// `who` cancels `r1`, and the request is abandoned right after the first event
/// `kind` is written: an agent that cancels its own Run dies with its session.
pub async fn cancel_abandoned_after(w: &World, who: &Actor, kind: EventKind) {
    let written = Arc::new(Pause {
        kind,
        reached: Default::default(),
        go: Default::default(),
    });
    *w.store.pause.lock().unwrap() = Some(written.clone());
    let (runs, who) = (w.runs.clone(), who.clone());
    let request = tokio::spawn(async move {
        let request: RunCommandRequest = serde_json::from_value(cancel_run()).unwrap();
        runs.run_command(&who, "r1".into(), request).await.status()
    });
    tokio::time::timeout(Duration::from_secs(10), written.reached.notified())
        .await
        .expect("the cancel never wrote the event it is abandoned after");

    request.abort();
    assert!(request.await.unwrap_err().is_cancelled());
    written.go.notify_one();
    settle().await;
}

#[tokio::test]
async fn a_cancel_whose_request_is_abandoned_still_halts_the_run() {
    let w = b_at_work(A_THEN_B).await;
    let alice = Actor::Identified {
        namespace: "test".into(),
        id: "alice".into(),
    };
    cancel_abandoned_after(&w, &alice, EventKind::NodeStopped).await;

    assert_cancelled(&w);
    assert_eq!(state(&w, "r1").nodes["b"].status, NodeStatus::Stopped);
    let live = w.tmux.live.lock().unwrap().clone();
    assert!(live.is_empty(), "sessions left: {live:?}");
    let events = w.store.events.lock().unwrap();
    for kind in [EventKind::NodeStopped, EventKind::RunHalted] {
        let written: Vec<_> = events.iter().filter(|e| e.kind == kind).collect();
        assert_eq!(written.len(), 1, "{kind:?}");
        assert_eq!(written[0].actor(), Some(alice.clone()), "{kind:?}");
    }
}

/// Whichever end `b` leads to, the cancel came before it was written.
#[tokio::test]
async fn a_cancel_before_the_end_is_written_halts_the_run_for_good() {
    for yaml in [A_THEN_B.to_string(), a_then_b_with_a_reason()] {
        let w = b_at_work(&yaml).await;
        let lock = w.runs.admission_lock().lock().await;
        complete(&w, "b", "done\n").await;
        settle().await;
        let cancel = send(&w, cancel_run()).await;
        drop(lock);

        let (status, body) = cancel.await.unwrap();
        settle().await;
        assert_eq!((status, &body["status"]), (200, &"halted".into()), "{body}");
        assert_cancelled(&w);
    }
}

#[tokio::test]
async fn a_cancel_after_the_end_is_written_is_refused() {
    let w = b_at_work(A_THEN_B).await;
    let end = hold(&w, EventKind::RunCompleted, None);
    complete(&w, "b", "done\n").await;
    settle().await;
    let cancel = send(&w, cancel_run()).await;
    end.notify_one();

    let (status, body) = cancel.await.unwrap();
    settle().await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "cannot cancel run in Completed state");
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    assert_eq!(ends(&w), vec![EventKind::RunCompleted]);
    let log = kinds(&w, "r1");
    assert!(!log.contains(&EventKind::RunPaused), "{log:?}");
}

/// The cancel's pause is on its way into the log when `b` ends: nothing
/// completes the Run between the two.
#[tokio::test]
async fn an_end_waits_for_the_pause_of_a_cancel_being_written() {
    let w = b_at_work(A_THEN_B).await;
    let pause = hold(&w, EventKind::RunPaused, None);
    let cancel = send(&w, cancel_run()).await;
    complete(&w, "b", "done\n").await;
    settle().await;
    pause.notify_one();

    let (status, body) = cancel.await.unwrap();
    settle().await;
    assert_eq!((status, &body["status"]), (200, &"halted".into()), "{body}");
    assert_cancelled(&w);
}

/// The first of two cancels halts the Run; the other one finds it halted.
#[tokio::test]
async fn two_cancels_at_once_halt_the_run_once() {
    let w = b_at_work(A_THEN_B).await;
    let halt = hold(&w, EventKind::RunHalted, None);
    let first = send(&w, cancel_run()).await;
    let second = send(&w, cancel_run()).await;
    for _ in 0..2 {
        halt.notify_one();
        settle().await;
    }

    assert_eq!(first.await.unwrap().0, 200);
    let (status, body) = second.await.unwrap();
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "cannot cancel run in Halted state");
    assert_cancelled(&w);
}

#[tokio::test]
async fn a_run_paused_as_it_ends_ends_once_on_resume() {
    for (yaml, end, status) in both_ends() {
        let w = b_at_work(&yaml).await;
        let lock = w.runs.admission_lock().lock().await;
        complete(&w, "b", "done\n").await;
        settle().await;
        command(&w, pause_run()).await;
        drop(lock);
        settle().await;
        let log = kinds(&w, "r1");
        assert_eq!(state(&w, "r1").status, RunStatus::Paused, "{log:?}");
        assert_eq!(ends(&w), vec![], "{log:?}");

        command(&w, serde_json::json!({ "kind": "resume_run" })).await;
        assert_eq!(state(&w, "r1").status, status);
        assert_eq!(ends(&w), vec![end]);
    }
}

/// The end has been decided and is on its way into the log: the pause comes
/// second, and says so.
#[tokio::test]
async fn a_pause_during_the_write_of_the_end_is_refused() {
    for (yaml, end, status) in both_ends() {
        let w = b_at_work(&yaml).await;
        let written = hold(&w, end.clone(), None);
        complete(&w, "b", "done\n").await;
        settle().await;
        let pause = send(&w, pause_run()).await;
        written.notify_one();

        let (code, body) = pause.await.unwrap();
        settle().await;
        assert_eq!(code, 409, "{body}");
        assert_eq!(
            body["error"],
            format!("cannot pause run in {status:?} state")
        );
        let log = kinds(&w, "r1");
        assert_eq!(state(&w, "r1").status, status, "{log:?}");
        assert_eq!(ends(&w), vec![end], "{log:?}");
        assert!(!log.contains(&EventKind::RunPaused), "{log:?}");
    }
}

/// The pause has read a live Run and is on its way into the log when `b` ends.
#[tokio::test]
async fn an_end_during_the_write_of_a_pause_waits_for_the_resume() {
    for (yaml, end, status) in both_ends() {
        let w = b_at_work(&yaml).await;
        let written = hold(&w, EventKind::RunPaused, None);
        let pause = send(&w, pause_run()).await;
        complete(&w, "b", "done\n").await;
        settle().await;
        written.notify_one();

        let (code, body) = pause.await.unwrap();
        assert_eq!(code, 200, "{body}");
        settle().await;
        let log = kinds(&w, "r1");
        assert_eq!(state(&w, "r1").status, RunStatus::Paused, "{log:?}");
        assert_eq!(ends(&w), vec![], "{log:?}");

        command(&w, serde_json::json!({ "kind": "resume_run" })).await;
        assert_eq!(state(&w, "r1").status, status);
        assert_eq!(ends(&w), vec![end]);
    }
}

/// A route to `End` forced on a paused Run waits for the resume, like a launch.
#[tokio::test]
async fn a_route_to_end_forced_during_a_pause_ends_the_run_on_resume() {
    let w = launched(A_THEN_B).await;
    command(&w, pause_run()).await;
    complete(&w, "a", "done\n").await;
    settle().await;
    let route = serde_json::json!({ "kind": "force_route", "from": "a", "target": "end" });
    command(&w, route).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Paused);
    assert_eq!(ends(&w), vec![]);

    command(&w, serde_json::json!({ "kind": "resume_run" })).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    assert_eq!(ends(&w), vec![EventKind::RunCompleted]);
}

/// The pass read the Run before the cancel, every node done.
#[tokio::test]
async fn a_completion_decided_before_a_cancel_is_not_written_after_it() {
    let w = b_at_work(A_THEN_B).await;
    let lock = w.runs.admission_lock().lock().await;
    complete(&w, "b", "done\n").await;
    settle().await;
    let before = state(&w, "r1");
    let expected = ["a".to_string(), "b".to_string()];
    assert!(should_complete_run(&before, &expected, false));
    let cancel = send(&w, cancel_run()).await;
    drop(lock);
    assert_eq!(cancel.await.unwrap().0, 200);
    settle().await;

    assert!(!maybe_complete_run(&w.runs, "r1", &expected, &before, false).await);
    assert_cancelled(&w);
}

#[tokio::test]
async fn a_run_parked_as_it_ends_stays_parked() {
    let w = launched(LOOP_BESIDE_C).await;
    let lock = w.runs.admission_lock().lock().await;
    complete(&w, "c", "done\n").await;
    settle().await;
    let mut park = event("r1", EventKind::RunInterrupted, None);
    park.payload = Some(serde_json::json!({
        "reason_code": "region_exhausted",
        "reason": "region_exhausted: out of laps",
        "region_id": "work_loop",
    }));
    append_event(&w.runs, &park).await.unwrap();
    drop(lock);
    settle().await;

    let (run, log) = (state(&w, "r1"), kinds(&w, "r1"));
    assert_eq!(run.status, RunStatus::AwaitingUser, "{log:?}");
    assert_eq!(
        run.awaiting_reason_code.as_deref(),
        Some("region_exhausted")
    );
    assert_eq!(ends(&w), vec![], "{log:?}");
}

/// `a` runs out of laps while the Run is being completed by `c`: the end came
/// first, no park is written.
#[tokio::test]
async fn a_loop_out_of_laps_does_not_park_a_run_that_ended() {
    let w = launched(LOOP_BESIDE_C).await;
    let lock = w.runs.admission_lock().lock().await;
    complete(&w, "c", "done\n").await;
    settle().await;
    complete(&w, "a", FAIL).await;
    settle().await;
    drop(lock);
    settle().await;

    let log = kinds(&w, "r1");
    assert_eq!(state(&w, "r1").status, RunStatus::Completed, "{log:?}");
    assert_eq!(ends(&w), vec![EventKind::RunCompleted], "{log:?}");
    assert!(!log.contains(&EventKind::RunInterrupted), "{log:?}");
}

/// The control of the two above: alone, the loop does park the Run.
#[tokio::test]
async fn a_loop_out_of_laps_parks_the_run() {
    let w = launched(LOOP_BESIDE_C).await;
    complete(&w, "a", FAIL).await;
    settle().await;
    complete(&w, "c", "done\n").await;
    settle().await;

    let (run, log) = (state(&w, "r1"), kinds(&w, "r1"));
    assert_eq!(run.status, RunStatus::AwaitingUser, "{log:?}");
    assert_eq!(
        run.awaiting_reason_code.as_deref(),
        Some("region_exhausted")
    );
    assert_eq!(ends(&w), vec![], "{log:?}");
}

/// A paused Run is still live: an end the log refuses purges nothing of it.
#[tokio::test]
async fn an_end_refused_on_a_paused_run_leaves_its_caches() {
    let w = launched(A_THEN_B).await;
    command(&w, pause_run()).await;

    let refused = append_event(&w.runs, &event("r1", EventKind::RunCompleted, None)).await;
    settle().await;

    let error = refused.unwrap_err().to_string();
    assert!(error.contains("run r1 is Paused"), "{error}");
    assert_eq!(ends(&w), vec![]);
    assert!(w.caches.0.lock().unwrap().is_empty());
}
