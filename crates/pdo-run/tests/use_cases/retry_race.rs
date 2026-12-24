//! A Retry and what else advances the same Run (the tail of a completion, an
//! edit of its pipeline), interleaved: it never launches what the Retry is
//! resetting.

use std::sync::Arc;
use std::time::Duration;

use pdo_kernel::Actor;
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
    let pause = Arc::new(Pause {
        kind,
        reached: Default::default(),
        go: Default::default(),
    });
    *w.store.pause.lock().unwrap() = Some(pause.clone());

    let runs = w.runs.clone();
    let retry = tokio::spawn(async move {
        let command = RetryNode {
            run_id: "r1".into(),
            node_id: "worker".into(),
        };
        runs.retry_node(&Actor::LocalOperator, command).await
    });
    pause.reached.notified().await;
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
            Advance::Tick => spawn_ready_after_event(&runs, "r1").await,
        }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    pause.go.notify_one();

    assert_eq!(retry.await.unwrap().status(), 200);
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
