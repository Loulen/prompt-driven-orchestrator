//! A Retry in a collection names one item (CORE-644): one that does not exist
//! is refused before anything is touched, by the preview too, and the preview
//! speaks of that item alone.

use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::retry_preview::retry_preview;
use pdo_run::domain::event::EventKind;
use serde_json::{json, Value};

use crate::fakes::*;

/// `worker`, then `second`, once per topic.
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

async fn record(w: &World, kind: EventKind, node: Option<&str>, iter: Option<i64>, data: Value) {
    let started = kind == EventKind::NodeStarted;
    let mut event = event("r1", kind, node);
    event.iter = iter;
    event.payload = Some(data);
    w.runs.append_event().execute(&event).await.unwrap();
    if let (true, Some(node), Some(iter)) = (started, node, iter) {
        w.tmux.live.lock().unwrap().insert(session(node, iter));
    }
}

fn session(node: &str, iter: i64) -> String {
    format!("pdo-r1-{node}-iter-{iter}")
}

/// `worker` done, `second` with two items: the first done, the second at work.
async fn two_items() -> World {
    let w = world();
    seed_run_of(&w, "r1", FAN).await;
    for kind in [EventKind::NodeStarted, EventKind::NodeCompleted] {
        record(&w, kind, Some("worker"), Some(1), json!({})).await;
    }
    let opened = json!({
        "region_id": "fan", "entry": "second", "members": ["second"], "total_items": 2,
    });
    record(&w, EventKind::CollectionStarted, None, None, opened).await;
    for (kind, item) in [
        (EventKind::NodeStarted, 1),
        (EventKind::NodeStarted, 2),
        (EventKind::NodeCompleted, 1),
    ] {
        record(&w, kind, Some("second"), Some(item), json!({})).await;
    }
    w.tmux.live.lock().unwrap().remove(&session("worker", 1));
    w.tmux.live.lock().unwrap().remove(&session("second", 1));
    w
}

async fn body(answer: axum::response::Response) -> (u16, Value) {
    let status = answer.status().as_u16();
    let bytes = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
    (status, serde_json::from_slice(&bytes.unwrap()).unwrap())
}

async fn retry(w: &World, node: &str, iter: Option<i64>) -> (u16, Value) {
    let command = RetryNode {
        run_id: "r1".into(),
        node_id: node.into(),
        iter,
    };
    body(w.runs.retry_node(&Actor::LocalOperator, command).await).await
}

async fn preview(w: &World, node: &str, iter: Option<i64>) -> (u16, Value) {
    body(retry_preview(&w.runs, "r1".into(), node.into(), iter).await).await
}

/// The Retry and its preview both answer « no », with `why`, and nothing moved.
async fn assert_refused(w: &World, node: &str, iter: Option<i64>, why: &str) {
    let before = kinds(w, "r1");
    let live = w.tmux.live.lock().unwrap().clone();
    for (status, answer) in [preview(w, node, iter).await, retry(w, node, iter).await] {
        assert_eq!(status, 409, "{answer}");
        assert_eq!(answer["error"], "retry_refused", "{answer}");
        assert_eq!(answer["session_killed"], false, "{answer}");
        let message = answer["message"].as_str().unwrap();
        assert!(message.contains(why), "{message}");
    }
    assert_eq!(kinds(w, "r1"), before, "nothing written");
    assert_eq!(*w.tmux.live.lock().unwrap(), live, "nothing stopped");
}

#[tokio::test]
async fn an_item_that_does_not_exist_is_refused() {
    let w = two_items().await;
    for item in [0, 3] {
        let why = format!("no item {item}: its items are 1 to 2");
        assert_refused(&w, "second", Some(item), &why).await;
    }
}

#[tokio::test]
async fn an_empty_list_has_nothing_to_replay() {
    let w = world();
    seed_run_of(&w, "r1", FAN).await;
    assert_refused(&w, "second", None, "no item to run again").await;
    let empty = json!({ "region_id": "fan" });
    record(&w, EventKind::CollectionEmpty, None, None, empty).await;
    assert_refused(&w, "second", Some(1), "no item to run again").await;
}

#[tokio::test]
async fn an_older_lap_of_a_plain_node_is_refused_and_its_current_one_taken() {
    let w = two_items().await;
    assert_refused(&w, "worker", Some(2), "cannot replay iteration 2").await;
    let (status, answer) = retry(&w, "worker", Some(1)).await;
    assert_eq!((status, &answer["iter"]), (200, &json!(2)), "{answer}");
}

#[tokio::test]
async fn a_refused_retry_leaves_an_ended_run_ended() {
    let w = two_items().await;
    record(
        &w,
        EventKind::NodeCompleted,
        Some("second"),
        Some(2),
        json!({}),
    )
    .await;
    record(&w, EventKind::RunCompleted, None, None, json!({})).await;
    assert_refused(&w, "second", Some(3), "its items are 1 to 2").await;
    assert_eq!(kinds(&w, "r1").last(), Some(&EventKind::RunCompleted));
}

#[tokio::test]
async fn the_preview_and_the_retry_of_a_finished_item_spare_the_one_at_work() {
    let w = two_items().await;
    let (status, answer) = preview(&w, "second", Some(1)).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["sessions_ended"], json!([]), "{answer}");
    let (_, answer) = preview(&w, "second", Some(2)).await;
    let ended = json!([{ "node_id": "second", "iter": 2 }]);
    assert_eq!(answer["sessions_ended"], ended, "{answer}");

    let (status, answer) = retry(&w, "second", Some(1)).await;
    assert_eq!((status, &answer["iter"]), (200, &json!(1)), "{answer}");
    let live = w.tmux.live.lock().unwrap().clone();
    assert!(live.contains(&session("second", 1)) && live.contains(&session("second", 2)));
    assert!(!kinds(&w, "r1").contains(&EventKind::NodeStopped));
}
