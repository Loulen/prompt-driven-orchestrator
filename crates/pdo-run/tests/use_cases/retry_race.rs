//! A Retry and what else advances the same Run (the tail of a completion, an
//! edit of its pipeline, a reopening), interleaved: it never launches what the
//! Retry is resetting.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use pdo_kernel::Actor;
use pdo_run::application::commands::RunCommandRequest;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::scheduler::advance::{complete_node, CompletionOrder};
use pdo_run::application::scheduler::node_completion::spawn_ready_after_event;
use pdo_run::domain::event::EventKind;

use crate::fakes::*;

/// The `iter`s `node` started on, in order.
fn starts(w: &World, node: &str) -> Vec<i64> {
    let events = w.store.events.lock().unwrap();
    events
        .iter()
        .filter(|e| e.kind == EventKind::NodeStarted && e.node_id.as_deref() == Some(node))
        .filter_map(|e| e.iter)
        .collect()
}

#[derive(Clone, Copy)]
enum Advance {
    /// The tail of `worker`'s completion.
    Tail,
    /// What an edit of the Run's pipeline runs.
    Tick,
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

async fn reached(pause: &Pause) {
    tokio::time::timeout(Duration::from_secs(10), pause.reached.notified())
        .await
        .unwrap_or_else(|_| panic!("no {:?} written", pause.kind));
}

/// The Retry of `worker`, answered with its status.
fn retry_worker(w: &World) -> impl Future<Output = u16> + Send + 'static {
    retry_worker_as(w, Actor::LocalOperator)
}

fn retry_worker_as(w: &World, who: Actor) -> impl Future<Output = u16> + Send + 'static {
    let runs = w.runs.clone();
    async move {
        let command = RetryNode {
            run_id: "r1".into(),
            node_id: "worker".into(),
            iter: None,
        };
        let answer = runs.retry_node(&who, command).await;
        answer.status().as_u16()
    }
}

/// `worker` done, `second` running; `worker` retried, the Retry stopped right
/// after its first write of `kind`, while `other` advances the Run.
async fn retried_during(other: Advance, kind: EventKind) -> World {
    let w = world();
    seed_relay(&w, "r1").await;
    write_out(&w, "r1", "worker");
    for (kind, node) in [
        (EventKind::NodeStarted, "worker"),
        (EventKind::NodeCompleted, "worker"),
        (EventKind::NodeStarted, "second"),
    ] {
        let event = event("r1", kind, Some(node));
        w.runs.append_event().execute(&event).await.unwrap();
    }
    let pause = pause_after(&w, kind);
    let retry = tokio::spawn(retry_worker(&w));
    reached(&pause).await;
    let runs = w.runs.clone();
    let advance = tokio::spawn(async move {
        match other {
            Advance::Tail => {
                complete_node(
                    &runs,
                    "r1",
                    "worker",
                    CompletionOrder::CompletionFirst,
                    false,
                )
                .await;
            }
            Advance::Tick => {
                spawn_ready_after_event(&runs, "r1").await;
            }
        }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    pause.go.notify_one();

    assert_eq!(retry.await.unwrap(), 200);
    advance.await.unwrap();
    w
}

#[tokio::test]
async fn a_tail_during_the_reset_launches_nothing_the_retry_resets() {
    let w = retried_during(Advance::Tail, EventKind::NodeInvalidated).await;
    assert_eq!(starts(&w, "worker"), [1, 2], "{:?}", kinds(&w, "r1"));
    assert_eq!(starts(&w, "second"), [1], "{:?}", kinds(&w, "r1"));
}

#[tokio::test]
async fn a_tail_that_comes_after_a_retry_does_not_fire_the_edges_of_a_reset_node() {
    let w = retried_during(Advance::Tail, EventKind::NodeStarted).await;
    assert_eq!(starts(&w, "worker"), [1, 2], "{:?}", kinds(&w, "r1"));
    assert_eq!(starts(&w, "second"), [1], "{:?}", kinds(&w, "r1"));
}

#[tokio::test]
async fn an_edit_of_the_pipeline_during_the_reset_launches_nothing_the_retry_resets() {
    let w = retried_during(Advance::Tick, EventKind::NodeInvalidated).await;
    assert_eq!(starts(&w, "worker"), [1, 2], "{:?}", kinds(&w, "r1"));
    assert_eq!(starts(&w, "second"), [1], "{:?}", kinds(&w, "r1"));
}

/// The reopening starts the dead nodes itself, a stopped one included: the
/// Retry of a node at work stops it first, and that node is not dead.
#[tokio::test]
async fn a_reopening_during_the_reset_does_not_start_the_node_the_retry_stopped() {
    let w = world();
    seed_relay(&w, "r1").await;
    for kind in [EventKind::NodeStarted, EventKind::NodeInterrupted] {
        let mut event = event("r1", kind, Some("worker"));
        event.payload = Some(serde_json::json!({ "reason": "session_died: gone" }));
        w.runs.append_event().execute(&event).await.unwrap();
    }
    let reopened = pause_after(&w, EventKind::CommandIssued);
    let runs = w.runs.clone();
    let reopening = tokio::spawn(async move {
        let request: RunCommandRequest =
            serde_json::from_value(serde_json::json!({ "kind": "reopen_run" })).unwrap();
        runs.run_command(&Actor::LocalOperator, "r1".into(), request)
            .await
    });
    reached(&reopened).await;
    // Started again meanwhile by someone else, then retried.
    let again = event("r1", EventKind::NodeStarted, Some("worker"));
    w.runs.append_event().execute(&again).await.unwrap();
    let stopped = pause_after(&w, EventKind::NodeStopped);
    let retry = tokio::spawn(retry_worker(&w));
    reached(&stopped).await;
    reopened.go.notify_one();
    tokio::time::sleep(Duration::from_millis(100)).await;
    stopped.go.notify_one();

    assert_eq!(retry.await.unwrap(), 200);
    reopening.await.unwrap();
    assert_eq!(starts(&w, "worker"), [1, 1, 2], "{:?}", kinds(&w, "r1"));
}

/// The page that asked the Retry is closed or reloaded before its answer: the
/// server drops the request, wherever the Retry is. The node starts all the
/// same, in the name of who retried it.
#[tokio::test]
async fn a_retry_whose_request_is_abandoned_still_starts_its_node() {
    for kind in [
        EventKind::NodeStopped,
        EventKind::NodeInvalidated,
        EventKind::NodeStarted,
    ] {
        let w = world();
        seed_relay(&w, "r1").await;
        write_out(&w, "r1", "worker");
        for (kind, node) in [
            (EventKind::NodeStarted, "worker"),
            (EventKind::NodeCompleted, "worker"),
            (EventKind::NodeStarted, "second"),
        ] {
            let event = event("r1", kind, Some(node));
            w.runs.append_event().execute(&event).await.unwrap();
        }
        let alice = Actor::Identified {
            namespace: "test".into(),
            id: "alice".into(),
        };
        let pause = pause_after(&w, kind.clone());
        let request = tokio::spawn(retry_worker_as(&w, alice.clone()));
        reached(&pause).await;
        request.abort();
        assert!(request.await.unwrap_err().is_cancelled());
        pause.go.notify_one();
        settle().await;

        let written = kinds(&w, "r1");
        assert_eq!(starts(&w, "worker"), [1, 2], "{written:?}");
        let live = w.tmux.live.lock().unwrap().clone();
        assert!(live.contains("pdo-r1-worker-iter-2"), "{kind:?}: {live:?}");
        let events = w.store.events.lock().unwrap();
        let started = events.iter().rfind(|e| e.kind == EventKind::NodeStarted);
        assert_eq!(started.and_then(|e| e.actor()), Some(alice), "{kind:?}");
    }
}
