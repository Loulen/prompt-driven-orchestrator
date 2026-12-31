//! Which item of a collection its node speaks for while some of them wait.

use serde_json::{json, Value};

use crate::domain::event::{Event, EventKind, EventKind::*};
use crate::domain::projection::project;
use crate::domain::state::{NodeStatus, RunState, RunStatus};

/// What happens to a lap: the event, its lap, its payload.
type LapEvent = (EventKind, i64, Value);

fn ev(minute: usize, kind: EventKind, iter: Option<i64>, payload: Value) -> Event {
    Event {
        id: None,
        run_id: "r".into(),
        ts: format!("2026-12-31T10:{minute:02}:00Z"),
        kind,
        node_id: iter.map(|_| "item".into()),
        iter,
        payload: Some(payload),
    }
}

fn plain(kind: EventKind, iter: i64) -> LapEvent {
    (kind, iter, json!({}))
}

fn asks(iter: i64, message: &str) -> LapEvent {
    let wait = json!({ "cause": "declared", "message": message });
    (NodeAwaitingUser, iter, wait)
}

fn dialog(iter: i64) -> LapEvent {
    let words = json!({
        "id": "folder_trust", "title": "Claude Code is asking you",
        "hint": "h", "summary": "asks whether to trust the folder",
    });
    let wait = json!({ "cause": "harness_dialog", "message": "Trust?", "dialog": words });
    (NodeAwaitingUser, iter, wait)
}

/// A collection of three whose items all started, then went through `laps`, one
/// a minute.
fn three(laps: Vec<LapEvent>) -> RunState {
    let region = json!({
        "region_id": "c", "total_items": 3, "entry": "item", "members": ["item"],
    });
    let mut log = vec![
        ev(0, RunStarted, None, json!({ "pipeline_name": "p" })),
        ev(0, CollectionStarted, None, region),
    ];
    log.extend((1..=3).map(|i| ev(0, NodeStarted, Some(i), json!({}))));
    let laps = laps.into_iter().enumerate();
    log.extend(laps.map(|(at, (kind, iter, payload))| ev(at + 1, kind, Some(iter), payload)));
    project(&log).unwrap()
}

/// The status of the node, the item it speaks for, how many others wait.
fn said(run: &RunState) -> (NodeStatus, i64, Option<i64>) {
    let node = &run.nodes["item"];
    let others = node.awaiting.as_ref().and_then(|wait| wait.others_waiting);
    let item = node.awaiting.as_ref().map(|wait| wait.item);
    assert!(item.is_none_or(|item| item == Some(node.iter)));
    (node.status.clone(), node.iter, others)
}

#[test]
fn the_node_waits_as_long_as_one_item_asks_whatever_the_others_do() {
    let question = || asks(1, "Which colour?");
    let siblings: Vec<(&str, Vec<LapEvent>)> = vec![
        ("the others work", vec![question()]),
        ("one completes", vec![question(), plain(NodeCompleted, 3)]),
        (
            "both complete",
            vec![question(), plain(NodeCompleted, 2), plain(NodeCompleted, 3)],
        ),
        (
            "they completed before",
            vec![plain(NodeCompleted, 3), plain(NodeCompleted, 2), question()],
        ),
        ("one is stopped", vec![question(), plain(NodeStopped, 3)]),
        ("one dies", vec![question(), plain(NodeInterrupted, 3)]),
        ("one starts again", vec![question(), plain(NodeStarted, 3)]),
        (
            "one waits for a slot",
            vec![question(), plain(NodeInterrupted, 3), plain(NodeWaiting, 3)],
        ),
        (
            "one is answered",
            vec![question(), asks(2, "Size?"), plain(NodeResumed, 2)],
        ),
    ];
    for (name, laps) in siblings {
        let run = three(laps);
        let node = &run.nodes["item"];
        assert_eq!(said(&run), (NodeStatus::AwaitingUser, 1, None), "{name}");
        assert_eq!((&node.completed_at, &node.failure_reason), (&None, &None));
        assert_eq!(run.status, RunStatus::AwaitingUser, "{name}");
        let reason = run.awaiting_reason.as_deref();
        assert_eq!(reason, Some("Item 1 asks: Which colour?"), "{name}");
        assert_eq!(run.awaiting_reason_code, None, "{name}");
    }
}

#[test]
fn the_first_that_asked_is_told_with_how_many_others_wait() {
    let mut laps = vec![asks(2, "Size?"), asks(1, "Colour?")];
    let run = three(laps.clone());
    assert_eq!(said(&run), (NodeStatus::AwaitingUser, 2, Some(1)));
    let reason = run.awaiting_reason.as_deref();
    assert_eq!(reason, Some("Item 2 asks: Size? · 1 more item waits"));

    // Asked again, it keeps its place.
    laps.extend([asks(2, "Which size?"), asks(3, "Shape?")]);
    let run = three(laps.clone());
    assert_eq!(said(&run), (NodeStatus::AwaitingUser, 2, Some(2)));
    let reason = run.awaiting_reason.as_deref();
    assert_eq!(reason, Some("Item 2 asks: Which size? · 2 more items wait"));

    laps.push(plain(NodeResumed, 2));
    let run = three(laps.clone());
    assert_eq!(said(&run), (NodeStatus::AwaitingUser, 1, Some(1)));

    laps.push(plain(NodeCompleted, 1));
    assert_eq!(said(&three(laps)), (NodeStatus::AwaitingUser, 3, None));
}

#[test]
fn each_item_keeps_its_own_wait() {
    let run = three(vec![asks(1, "Colour?"), dialog(3)]);
    let node = &run.nodes["item"];
    let message = |iter| node.lap_awaiting(iter).and_then(|w| w.message.as_deref());
    assert_eq!(message(1), Some("Colour?"));
    assert_eq!(message(2), None);
    assert_eq!(message(3), Some("Trust?"));
    assert_eq!(node.awaiting_laps(), [1, 3]);
}

#[test]
fn a_dialog_names_its_node_its_item_and_where_to_answer() {
    let run = three(vec![dialog(1), dialog(2)]);
    let expected = "item, item 1: asks whether to trust the folder · \
                    answer in the node's terminal · 1 more item waits";
    assert_eq!(run.awaiting_reason.as_deref(), Some(expected));
}

#[test]
fn a_question_comes_before_an_item_parked_on_its_child_runs() {
    let parked = (NodeAwaitingUser, 1, json!({ "reason": "children_pending" }));
    let run = three(vec![parked.clone()]);
    assert_eq!(said(&run), (NodeStatus::AwaitingUser, 1, None));
    let run = three(vec![parked, asks(2, "Size?")]);
    assert_eq!(said(&run), (NodeStatus::AwaitingUser, 2, None));
}

#[test]
fn the_node_is_completed_once_all_its_items_ended() {
    use NodeStatus::{AwaitingUser, Completed, Running};
    let steps = [
        (asks(1, "Colour?"), (AwaitingUser, 1)),
        (plain(NodeCompleted, 3), (AwaitingUser, 1)),
        (plain(NodeResumed, 1), (Running, 2)),
        (plain(NodeCompleted, 2), (Running, 1)),
        (plain(NodeCompleted, 1), (Completed, 3)),
    ];
    for upto in 1..=steps.len() {
        let laps = steps[..upto].iter().map(|(lap, _)| lap.clone()).collect();
        let run = three(laps);
        let (status, iter, _) = said(&run);
        assert_eq!((status, iter), steps[upto - 1].1, "after {upto} steps");
        let completed_at = &run.nodes["item"].completed_at;
        assert_eq!(completed_at.is_some(), upto == steps.len());
    }
}

/// The failure of an item ends the Run: no question hides it.
#[test]
fn a_question_hides_no_failure() {
    let run = three(vec![asks(1, "Colour?"), plain(NodeFailed, 3)]);
    assert_eq!(run.nodes["item"].status, NodeStatus::Failed);
}

/// A Start of a node that speaks for item 1 never opens the lap of item 2.
#[test]
fn a_start_opens_no_lap_of_an_item() {
    let run = three(vec![asks(1, "Colour?")]);
    assert_eq!(run.nodes["item"].next_start_iter(), 4);
}
