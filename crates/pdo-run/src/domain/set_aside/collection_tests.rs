//! The items of a collection, each with its own session, when their Run is set
//! aside: the node reads one status for all of them.

use super::tests::{event, live};
use super::*;
use crate::domain::event::{Event, EventKind};
use crate::domain::projection::project;

/// Two items of one collection, by lap: each `laps` event on `item`.
fn collection(laps: &[(EventKind, i64)]) -> Vec<Event> {
    let mut opened = event(
        EventKind::CollectionStarted,
        serde_json::json!({ "region_id": "c", "total_items": 2, "entry": "item" }),
    );
    (opened.node_id, opened.iter) = (None, None);
    let mut events = vec![
        event(
            EventKind::RunStarted,
            serde_json::json!({ "pipeline_name": "p" }),
        ),
        opened,
    ];
    events.extend(laps.iter().map(|(kind, iter)| {
        let mut of_lap = event(kind.clone(), serde_json::json!({ "cause": "declared" }));
        of_lap.node_id = Some("item".into());
        of_lap.iter = Some(*iter);
        of_lap
    }));
    events
}

/// A node that reads `interrupted` for a dead item holds the Run back for the
/// one at work.
#[test]
fn a_drain_waits_for_the_item_at_work_beside_a_dead_one() {
    let log = collection(&[
        (EventKind::NodeStarted, 1),
        (EventKind::NodeStarted, 2),
        (EventKind::NodeInterrupted, 1),
    ]);
    let r = project(&log).unwrap();
    assert_eq!(r.nodes["item"].status, NodeStatus::Interrupted);
    let refused = check_with(&r, true, &live(&r, true), Asking::Drain).unwrap_err();
    assert_eq!(refused.code, SET_ASIDE_NODE_WORKING);
    assert_eq!(refused.node_id.as_deref(), Some("item"));
    let cut = check_with(&r, true, &live(&r, true), Asking::DrainCutting).unwrap();
    assert_eq!(
        cut.iter().map(|n| (n.iter, n.cut)).collect::<Vec<_>>(),
        vec![(2, true)]
    );
}

/// The item that waits is set aside, whichever it is.
#[test]
fn an_item_waiting_behind_a_completed_one_sets_its_node_aside() {
    let mut log = collection(&[
        (EventKind::NodeStarted, 1),
        (EventKind::NodeStarted, 2),
        (EventKind::NodeCompleted, 2),
        (EventKind::NodeAwaitingUser, 1),
    ]);
    let r = project(&log).unwrap();
    let nodes = check(&r, true, &live(&r, true)).unwrap();
    assert_eq!(nodes, vec![("item".into(), 1)]);
    let mut aside = event(
        EventKind::RunSetAside,
        serde_json::json!({ "runner": "A", "nodes": [{ "node_id": "item", "iter": 1 }] }),
    );
    (aside.node_id, aside.iter) = (None, None);
    log.push(aside);
    assert!(project(&log).unwrap().nodes["item"].set_aside);
}

/// CORE-676: its node reads `awaiting_user` for the item that asks; the sibling
/// at work keeps the Run's place, whichever of them asked.
#[test]
fn an_item_waiting_beside_one_at_work_is_not_set_aside() {
    for (asks, works) in [(1, 2), (2, 1)] {
        let r = project(&collection(&[
            (EventKind::NodeStarted, 1),
            (EventKind::NodeStarted, 2),
            (EventKind::NodeAwaitingUser, asks),
        ]))
        .unwrap();
        assert_eq!(r.nodes["item"].status, NodeStatus::AwaitingUser);
        let refused = check(&r, true, &live(&r, true)).unwrap_err();
        assert_eq!(refused.code, SET_ASIDE_NODE_WORKING);
        let cut = check_with(&r, true, &live(&r, true), Asking::DrainCutting).unwrap();
        let cut: Vec<_> = cut.iter().filter(|n| n.cut).map(|n| n.iter).collect();
        assert_eq!(cut, [works]);
    }
}

/// The items come back one by one: their node is set aside until none waits.
#[test]
fn a_node_stays_set_aside_until_its_last_item_left_its_wait() {
    let mut log = collection(&[
        (EventKind::NodeStarted, 1),
        (EventKind::NodeStarted, 2),
        (EventKind::NodeAwaitingUser, 1),
        (EventKind::NodeAwaitingUser, 2),
    ]);
    let laps = serde_json::json!([
        { "node_id": "item", "iter": 1 }, { "node_id": "item", "iter": 2 },
    ]);
    let mut aside = event(EventKind::RunSetAside, serde_json::json!({ "nodes": laps }));
    (aside.node_id, aside.iter) = (None, None);
    log.push(aside);
    for (iter, still_aside) in [(1, true), (2, false)] {
        let mut stopped = event(EventKind::NodeStopped, serde_json::json!({}));
        (stopped.node_id, stopped.iter) = (Some("item".into()), Some(iter));
        log.push(stopped);
        let node = &project(&log).unwrap().nodes["item"];
        assert_eq!(node.set_aside, still_aside, "item {iter} stopped");
    }
}
