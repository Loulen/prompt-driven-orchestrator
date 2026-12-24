//! A Retry stops the session of every node it resets before it starts its own
//! node: they would work on, seen by nobody, in the tree it starts again in.

use pdo_kernel::Actor;
use pdo_run::application::ports::InstanceDefaults;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::domain::event::EventKind;

use crate::fakes::*;

/// Record `kind` on lap `iter` of `node`; a lap that starts opens its session.
async fn record(w: &World, kind: EventKind, node: &str, iter: i64) {
    let started = kind == EventKind::NodeStarted;
    let mut event = event("r1", kind, Some(node));
    event.iter = Some(iter);
    w.runs.append_event().execute(&event).await.unwrap();
    if started {
        w.tmux.live.lock().unwrap().insert(session(node, iter));
    }
}

fn session(node: &str, iter: i64) -> String {
    format!("pdo-r1-{node}-iter-{iter}")
}

/// `worker` done and its session gone.
async fn worker_done() -> World {
    let w = world();
    seed_relay(&w, "r1").await;
    record(&w, EventKind::NodeStarted, "worker", 1).await;
    record(&w, EventKind::NodeCompleted, "worker", 1).await;
    w.tmux.live.lock().unwrap().clear();
    w
}

async fn retry(w: &World, node: &str) {
    let command = RetryNode {
        run_id: "r1".into(),
        node_id: node.into(),
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, command).await;
    assert_eq!(answer.status().as_u16(), 200);
}

/// The sessions of `r1` still alive, sorted.
fn live(w: &World) -> Vec<String> {
    let mut live: Vec<String> = w.tmux.live.lock().unwrap().iter().cloned().collect();
    live.retain(|s| s.starts_with("pdo-r1-"));
    live.sort();
    live
}

/// Where lap `iter` of `node` is stopped in the log, and where `node` is reset.
fn stop_and_reset(w: &World, node: &str, iter: i64) -> (Option<usize>, Option<usize>) {
    let events = w.store.events.lock().unwrap();
    let of = |kind: EventKind, iter: Option<i64>| {
        events.iter().position(|e| {
            e.kind == kind
                && e.node_id.as_deref() == Some(node)
                && (iter.is_none() || e.iter == iter)
        })
    };
    (
        of(EventKind::NodeStopped, Some(iter)),
        of(EventKind::NodeInvalidated, None),
    )
}

fn assert_stopped_then_reset(w: &World, node: &str, iter: i64) {
    let (stop, reset) = stop_and_reset(w, node, iter);
    assert!(
        stop.is_some() && stop < reset,
        "{node}#{iter} stopped at {stop:?}, reset at {reset:?}: {:?}",
        kinds(w, "r1")
    );
}

#[tokio::test]
async fn a_node_at_work_after_the_retried_one_is_stopped() {
    let w = worker_done().await;
    record(&w, EventKind::NodeStarted, "second", 1).await;

    retry(&w, "worker").await;

    assert_eq!(live(&w), [session("worker", 2)]);
    assert_stopped_then_reset(&w, "second", 1);
}

#[tokio::test]
async fn a_node_waiting_for_a_person_after_the_retried_one_is_stopped() {
    let w = worker_done().await;
    record(&w, EventKind::NodeStarted, "second", 1).await;
    record(&w, EventKind::NodeAwaitingUser, "second", 1).await;

    retry(&w, "worker").await;

    assert_eq!(live(&w), [session("worker", 2)]);
    assert_stopped_then_reset(&w, "second", 1);
}

/// A retried node is reset too, and may hold its session while it waits.
#[tokio::test]
async fn a_retried_node_waiting_for_a_person_is_stopped() {
    let w = world();
    seed_relay(&w, "r1").await;
    record(&w, EventKind::NodeStarted, "worker", 1).await;
    record(&w, EventKind::NodeAwaitingUser, "worker", 1).await;

    retry(&w, "worker").await;

    assert_eq!(live(&w), [session("worker", 2)]);
    assert_stopped_then_reset(&w, "worker", 1);
}

/// The laps of a collection work side by side: the node's own `iter` names
/// one of them only.
#[tokio::test]
async fn every_lap_at_work_of_a_collection_after_the_retried_node_is_stopped() {
    let w = worker_done().await;
    let mut opened = event("r1", EventKind::CollectionStarted, None);
    opened.payload = Some(serde_json::json!({
        "region_id": "fan", "entry": "second", "members": ["second"], "total_items": 3,
    }));
    w.runs.append_event().execute(&opened).await.unwrap();
    for lap in 1..=3 {
        record(&w, EventKind::NodeStarted, "second", lap).await;
    }
    record(&w, EventKind::NodeCompleted, "second", 2).await;
    w.tmux.live.lock().unwrap().remove(&session("second", 2));

    retry(&w, "worker").await;

    assert_eq!(live(&w), [session("worker", 2)]);
    assert_stopped_then_reset(&w, "second", 1);
    assert_stopped_then_reset(&w, "second", 3);
    assert_eq!(stop_and_reset(&w, "second", 2).0, None, "lap 2 was done");
}

#[tokio::test]
async fn a_node_already_done_after_the_retried_one_is_not_stopped() {
    let w = worker_done().await;
    record(&w, EventKind::NodeStarted, "second", 1).await;
    record(&w, EventKind::NodeCompleted, "second", 1).await;

    retry(&w, "worker").await;

    assert_eq!(stop_and_reset(&w, "second", 1).0, None);
}

/// Two sessions stopped, one started: the slot left goes to the node of
/// another Run that waits for it.
#[tokio::test]
async fn the_slot_a_retry_frees_starts_a_node_that_waits_for_it() {
    let w = world();
    *w.settings.defaults.lock().unwrap() = Some(InstanceDefaults {
        session_cap: Some(2),
        ..InstanceDefaults::default()
    });
    seed_relay(&w, "r1").await;
    record(&w, EventKind::NodeStarted, "worker", 1).await;
    record(&w, EventKind::NodeStarted, "second", 1).await;
    seed_relay(&w, "queued").await;
    advance_run(&w.runs, "queued").await;
    assert!(!kinds(&w, "queued").contains(&EventKind::NodeStarted));

    retry(&w, "worker").await;

    assert_eq!(live(&w), [session("worker", 2)]);
    assert!(
        kinds(&w, "queued").contains(&EventKind::NodeStarted),
        "{:?}",
        kinds(&w, "queued")
    );
}
