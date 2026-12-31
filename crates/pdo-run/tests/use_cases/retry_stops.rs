//! A Retry stops the session of every node it resets before it starts its own
//! node: they would work on, seen by nobody, in the tree it starts again in.
//! Its preview names those sessions, for the confirmation to ask first.

use pdo_kernel::Actor;
use pdo_run::application::ports::InstanceDefaults;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::retry_preview::retry_preview;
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

/// Retry `node`, and check its preview announced the very sessions it stopped.
async fn retry(w: &World, node: &str) {
    let announced = announced(w, node).await;
    let command = RetryNode {
        run_id: "r1".into(),
        node_id: node.into(),
        iter: None,
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, command).await;
    assert_eq!(answer.status().as_u16(), 200);
    let events = w.store.events.lock().unwrap();
    let stopped: Vec<(String, i64)> = events
        .iter()
        .filter(|e| e.run_id == "r1" && e.kind == EventKind::NodeStopped)
        .map(|e| (e.node_id.clone().unwrap(), e.iter.unwrap()))
        .collect();
    assert_eq!(announced, stopped);
}

async fn preview(w: &World, node: &str) -> serde_json::Value {
    let answer = retry_preview(&w.runs, "r1".into(), node.into(), None).await;
    assert_eq!(answer.status().as_u16(), 200);
    let body = axum::body::to_bytes(answer.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&body).unwrap()
}

/// The sessions the preview of the Retry of `node` says it ends, as
/// `(node, iter)`.
async fn announced(w: &World, node: &str) -> Vec<(String, i64)> {
    let preview = preview(w, node).await;
    let ended = preview["sessions_ended"].as_array().unwrap().iter();
    ended
        .map(|s| {
            let node = s["node_id"].as_str().unwrap().to_string();
            (node, s["iter"].as_i64().unwrap())
        })
        .collect()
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

/// `worker`, then `second` once per topic.
const FAN: &str = r#"
name: relay
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: worker, name: worker, type: agent, outputs: [{ name: out }] }
  - { id: second, name: second, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: worker, port: task } }
  - { source: { node: worker, port: out }, target: { node: second, port: task } }
  - { source: { node: second, port: out }, target: { node: end, port: result } }
loops:
  - { id: fan, kind: collection, over: topics, members: [second] }
"#;

/// The collection after the retried node is played again whole (CORE-722): the
/// reset of its entry says so, once its items are stopped.
#[tokio::test]
async fn the_reset_of_a_collection_after_the_retried_node_is_on_its_entry_only() {
    let w = world();
    seed_run_of(&w, "r1", FAN).await;
    record(&w, EventKind::NodeStarted, "worker", 1).await;
    record(&w, EventKind::NodeCompleted, "worker", 1).await;
    let mut opened = event("r1", EventKind::CollectionStarted, None);
    opened.payload = Some(serde_json::json!({
        "region_id": "fan", "entry": "second", "members": ["second"], "total_items": 3,
    }));
    w.runs.append_event().execute(&opened).await.unwrap();
    for item in 1..=3 {
        record(&w, EventKind::NodeStarted, "second", item).await;
    }
    record(&w, EventKind::NodeCompleted, "second", 2).await;
    w.tmux.live.lock().unwrap().clear();
    for item in [1, 3] {
        w.tmux.live.lock().unwrap().insert(session("second", item));
    }

    retry(&w, "worker").await;

    assert_eq!(live(&w), [session("worker", 2)]);
    assert_stopped_then_reset(&w, "second", 1);
    assert_stopped_then_reset(&w, "second", 3);
    let events = w.store.events.lock().unwrap();
    let resets: Vec<_> = events
        .iter()
        .filter(|e| e.kind == EventKind::NodeInvalidated)
        .map(|e| {
            let collection = e.payload.as_ref().unwrap().get("collection").cloned();
            (e.node_id.as_deref().unwrap(), collection)
        })
        .collect();
    let fan = Some(serde_json::json!("fan"));
    assert_eq!(resets, [("worker", None), ("end", None), ("second", fan)]);
}

#[tokio::test]
async fn a_node_already_done_after_the_retried_one_is_not_stopped() {
    let w = worker_done().await;
    record(&w, EventKind::NodeStarted, "second", 1).await;
    record(&w, EventKind::NodeCompleted, "second", 1).await;

    retry(&w, "worker").await;

    assert_eq!(stop_and_reset(&w, "second", 1).0, None);
}

/// The node after the retried one has written nothing yet: the preview counts
/// no artifact, and still names the session the Retry ends.
#[tokio::test]
async fn the_preview_names_a_session_at_work_downstream_that_wrote_nothing() {
    let w = worker_done().await;
    assert_eq!(announced(&w, "worker").await, []);

    record(&w, EventKind::NodeStarted, "second", 1).await;

    assert_eq!(announced(&w, "worker").await, [("second".to_string(), 1)]);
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

/// `worker` and `second` as a bounded loop, `second` sending back to `worker`.
const LOOP: &str = r#"
name: relay
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: worker, name: worker, type: agent, outputs: [{ name: out }] }
  - { id: second, name: second, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: worker, port: task } }
  - { source: { node: worker, port: out }, target: { node: second, port: task } }
  - source: { node: second, port: out }
    target: { node: worker, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: second, port: out }
    target: { node: end, port: result }
    when: { verdict: { eq: PASS } }
loops:
  - { id: lap, kind: bounded, members: [worker, second], max_iter: 3 }
"#;

/// The confirmation counts what the Retry deletes: on lap 2, the lap 1 of the
/// reviewer is kept (CORE-643).
#[tokio::test]
async fn the_preview_does_not_count_a_reviewer_whose_earlier_laps_are_kept() {
    let w = world();
    seed_run_of(&w, "r1", LOOP).await;
    for node in ["worker", "second"] {
        record(&w, EventKind::NodeStarted, node, 1).await;
        record(&w, EventKind::NodeCompleted, node, 1).await;
    }
    record(&w, EventKind::NodeStarted, "worker", 2).await;
    let artifacts = w.repo.path().join(".pdo/runs/r1/worktree/.pdo/artifacts");
    let wrote = |lap: i64| {
        let dir = artifacts.join(format!("second/iter-{lap}/out"));
        std::fs::create_dir_all(dir).unwrap();
    };

    wrote(1);
    let answer = preview(&w, "worker").await;
    assert_eq!(answer["with_artifacts"], serde_json::json!([]));
    assert_eq!(answer["affected_count"], 0);
    assert_eq!(answer["downstream"], serde_json::json!(["end", "second"]));

    wrote(2);
    let answer = preview(&w, "worker").await;
    assert_eq!(answer["with_artifacts"], serde_json::json!(["second"]));
    assert_eq!(answer["downstream"], serde_json::json!(["end", "second"]));
}
