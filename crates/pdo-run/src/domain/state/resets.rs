//! The nodes taken out of [`RunState::nodes`] to run again, and the laps they
//! had completed that stay readable as inputs (CORE-643). The scheduler reads a
//! node absent from `nodes` as not run, so a lap kept here is never taken for a
//! node done. An item of a collection is taken out alone (CORE-644).

use std::collections::{HashMap, HashSet};

use super::{IterationInfo, NodeState, NodeStatus, RunState};

/// Internal to the projection, never on the wire.
#[derive(Debug, Clone, Default)]
pub struct Resets {
    nodes: HashSet<String>,
    /// Node id -> its completed laps still readable, ascending.
    kept: HashMap<String, Vec<IterationInfo>>,
}

impl Resets {
    /// Is `node_id` absent from the state because it was reset, not because it
    /// never ran?
    pub fn contains(&self, node_id: &str) -> bool {
        self.nodes.contains(node_id) || self.kept.contains_key(node_id)
    }

    pub fn insert(&mut self, node_id: String) {
        self.nodes.insert(node_id);
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The laps `node_id` completed before its reset that its consumers still
    /// read.
    pub fn kept_laps(&self, node_id: &str) -> &[IterationInfo] {
        self.kept.get(node_id).map_or(&[], Vec::as_slice)
    }

    /// Keep the laps `node`, taken out of the state, had completed.
    pub fn keep(&mut self, node: &NodeState) {
        // The one lap of a pruned node is the skip of a branch not taken.
        if node.pruned {
            return;
        }
        let done = node
            .iterations
            .iter()
            .filter(|lap| lap.status.is_settled_complete());
        for lap in done {
            let laps = self.kept.entry(node.node_id.clone()).or_default();
            laps.retain(|kept| kept.iter != lap.iter);
            laps.push(lap.clone());
            laps.sort_by_key(|kept| kept.iter);
        }
    }

    /// Forget the laps of `node_id` from `lap` on: they are played again.
    pub fn forget_from(&mut self, node_id: &str, lap: i64) {
        if let Some(laps) = self.kept.get_mut(node_id) {
            laps.retain(|kept| kept.iter < lap);
            if laps.is_empty() {
                self.kept.remove(node_id);
            }
        }
    }

    /// Forget every lap of `node_id`.
    pub fn forget(&mut self, node_id: &str) {
        self.kept.remove(node_id);
    }
}

impl RunState {
    /// Take lap `item` of `node_id`, a member of a collection, out of the state
    /// to run again. Its other items stay as they are, and its collection reads
    /// open again: its barrier waits for that item, then fires once more.
    pub fn reset_item(&mut self, node_id: &str, item: i64) {
        for collection in self.collection_states.values_mut() {
            if collection.governs(node_id) {
                collection.done = false;
            }
        }
        let Some(node) = self.nodes.get_mut(node_id) else {
            return;
        };
        node.iterations.retain(|row| row.iter != item);
        // The node speaks for another item, queued or whose launch failed, that
        // has no row of its own.
        let has_row = node.iterations.iter().any(|row| row.iter == node.iter);
        let speaks_for_another = node.iter != item
            && !has_row
            && matches!(node.status, NodeStatus::Waiting | NodeStatus::Interrupted);
        if speaks_for_another {
            return;
        }
        let Some(last) = node.iterations.iter().max_by_key(|row| row.iter) else {
            self.nodes.remove(node_id);
            self.invalidated.insert(node_id.to_string());
            self.invalidated.forget(node_id);
            return;
        };
        node.status = last.status.clone();
        node.iter = last.iter;
        node.started_at = last.started_at.clone();
        node.completed_at = last.completed_at.clone();
        // What the node said of the lap taken out.
        node.failure_reason = None;
        node.skip_reason = None;
        node.awaiting = None;
        node.frontmatter_violations = Vec::new();
        node.missing_outputs = Vec::new();
    }

    /// The completed laps of `node_id` its consumers may read: the ones a Retry
    /// kept, then the ones in its history. The skip of a pruned node counts only
    /// for a node that has nothing else to read.
    pub fn completed_laps(&self, node_id: &str) -> impl Iterator<Item = &IterationInfo> {
        let kept = self.invalidated.kept_laps(node_id);
        let history = self
            .nodes
            .get(node_id)
            .filter(|node| !node.pruned || kept.is_empty())
            .map_or(&[][..], |node| node.iterations.as_slice());
        kept.iter()
            .chain(history)
            .filter(|lap| lap.status.is_settled_complete())
    }

    /// Does `node_id` deliver nothing because its branch was not taken
    /// ([`RunState::is_pruned`])? A lap it completed before a Retry still
    /// delivers: without the Retry, the node would not have been pruned.
    pub fn delivers_nothing(&self, node_id: &str) -> bool {
        self.is_pruned(node_id) && self.invalidated.kept_laps(node_id).is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::{Event, EventKind};
    use crate::domain::projection::project;
    use pretty_assertions::assert_eq;
    use serde_json::{json, Value};
    use EventKind::{
        NodeCompleted as Done, NodeInterrupted as Dead, NodeInvalidated, NodeStarted as Start,
        NodeStopped as Stopped, NodeWaiting as Waits,
    };

    fn event(kind: EventKind, iter: Option<i64>, payload: Value) -> Event {
        let run_wide = matches!(
            kind,
            EventKind::RunStarted
                | EventKind::CollectionStarted
                | EventKind::CollectionEmpty
                | EventKind::CollectionDone
        );
        Event {
            id: None,
            run_id: "r".into(),
            ts: format!("t{}", iter.unwrap_or(0)),
            kind,
            node_id: (!run_wide).then(|| "work".into()),
            iter,
            payload: Some(payload),
        }
    }

    /// `work`, run once for each of `items` items, after `laps`; `closed` when
    /// its barrier fired.
    fn collection(items: i64, laps: &[(EventKind, i64)], closed: bool) -> Vec<Event> {
        let mut log = vec![
            event(EventKind::RunStarted, None, json!({ "pipeline_name": "p" })),
            event(
                EventKind::CollectionStarted,
                None,
                json!({ "region_id": "fan", "entry": "work", "total_items": items }),
            ),
        ];
        log.extend(laps.iter().map(|(kind, iter)| {
            let reason = json!({ "reason": format!("session_died: item {iter}") });
            event(kind.clone(), Some(*iter), reason)
        }));
        if closed {
            let done = json!({ "region_id": "fan" });
            log.push(event(EventKind::CollectionDone, None, done));
        }
        log
    }

    /// The Run once the reset `payload` is on its log.
    fn after(mut log: Vec<Event>, payload: Value) -> RunState {
        log.push(event(NodeInvalidated, None, payload));
        project(&log).unwrap()
    }

    fn rows(run: &RunState) -> Vec<(i64, NodeStatus)> {
        let rows = run.nodes["work"].iterations.iter();
        rows.map(|row| (row.iter, row.status.clone())).collect()
    }

    #[test]
    fn an_item_reset_leaves_the_others_and_opens_its_collection_again() {
        let log = collection(3, &[(Start, 1), (Start, 2), (Start, 3), (Done, 2)], false);
        let mut closed = log.clone();
        closed.extend(collection(3, &[(Done, 1), (Done, 3)], true).split_off(2));
        assert!(project(&closed).unwrap().collection_states["fan"].done);

        let run = after(closed, json!({ "lap": 3 }));
        assert!(!run.collection_states["fan"].done);
        assert_eq!(
            rows(&run),
            [(1, NodeStatus::Completed), (2, NodeStatus::Completed)]
        );
        let node = &run.nodes["work"];
        assert_eq!((node.iter, &node.status), (2, &NodeStatus::Completed));
        assert_eq!(run.completed_iters("work"), [1, 2]);

        let run = after(log, json!({ "lap": 2 }));
        assert_eq!(
            rows(&run),
            [(1, NodeStatus::Running), (3, NodeStatus::Running)]
        );
    }

    /// The Retry stops the item first: the node then says so of itself.
    #[test]
    fn a_node_no_longer_speaks_for_the_item_reset() {
        let log = collection(2, &[(Start, 1), (Start, 2), (Done, 1), (Stopped, 2)], false);
        let run = after(log, json!({ "lap": 2 }));
        let node = &run.nodes["work"];
        assert_eq!((node.iter, &node.status), (1, &NodeStatus::Completed));
        assert_eq!(node.failure_reason, None);
        assert_eq!(node.completed_at.as_deref(), Some("t1"));
    }

    #[test]
    fn the_only_item_reset_reads_as_not_run() {
        let log = collection(1, &[(Start, 1), (Done, 1)], true);
        let run = after(log, json!({ "lap": 1 }));
        assert!(!run.nodes.contains_key("work"));
        assert!(run.invalidated.contains("work"));
        assert_eq!(run.latest_completed_iter("work"), None);
        assert!(!run.collection_states["fan"].done);
    }

    #[test]
    fn the_other_dead_item_keeps_its_reason() {
        let log = collection(2, &[(Start, 1), (Start, 2), (Dead, 2), (Dead, 1)], false);
        let run = after(log, json!({ "lap": 1 }));
        let node = &run.nodes["work"];
        assert_eq!((node.iter, &node.status), (2, &NodeStatus::Interrupted));
        let reason = node.failure_reason.as_deref();
        assert_eq!(reason, Some("session_died: item 2"));
    }

    #[test]
    fn an_item_that_waits_for_a_slot_keeps_waiting() {
        let log = collection(3, &[(Start, 1), (Start, 2), (Done, 1), (Waits, 3)], false);
        let run = after(log, json!({ "lap": 1 }));
        let node = &run.nodes["work"];
        assert_eq!((node.iter, &node.status), (2, &NodeStatus::Running));
        assert_eq!(
            rows(&run),
            [(2, NodeStatus::Running), (3, NodeStatus::Waiting)]
        );
    }

    /// Every log older than `lap`, and a node after the collection.
    #[test]
    fn a_reset_without_an_item_takes_the_whole_node_out() {
        let log = collection(2, &[(Start, 1), (Start, 2), (Done, 1), (Done, 2)], true);
        for payload in [json!({}), json!({ "from_lap": 1 })] {
            let run = after(log.clone(), payload);
            assert!(!run.nodes.contains_key("work"));
            assert!(run.collection_states["fan"].done, "as before");
            assert_eq!(run.latest_completed_iter("work"), None);
        }
    }

    /// A Retry before the collection (CORE-722): the next list is played whole,
    /// whatever the one before it came to.
    #[test]
    fn a_reset_that_names_the_collection_lets_the_next_list_be_played() {
        let both = [(Start, 1), (Start, 2), (Done, 1), (Done, 2)];
        let empty = vec![
            event(EventKind::RunStarted, None, json!({ "pipeline_name": "p" })),
            event(
                EventKind::CollectionEmpty,
                None,
                json!({ "region_id": "fan" }),
            ),
        ];
        for (case, mut log) in [
            ("at work", collection(2, &both[..3], false)),
            ("done", collection(2, &both, true)),
            ("empty", empty),
        ] {
            assert!(project(&log).unwrap().collection_states.contains_key("fan"));
            log.push(event(NodeInvalidated, None, json!({ "collection": "fan" })));
            let run = project(&log).unwrap();
            assert!(run.collection_states.is_empty(), "{case}");
            assert!(!run.nodes.contains_key("work"), "{case}");

            log.extend(collection(3, &[], false).split_off(1));
            let fan = &project(&log).unwrap().collection_states["fan"];
            assert_eq!((fan.total_items, fan.done), (3, false), "{case}");
        }
    }

    /// The re-open of an ended Run drops a dead node to run it again; not one
    /// whose other items are done.
    #[test]
    fn a_reopen_keeps_the_items_of_a_collection_beside_a_dead_one() {
        let mut log = collection(2, &[(Start, 1), (Start, 2), (Done, 1), (Dead, 2)], false);
        let mut on_run = |kind, payload| {
            let mut event = event(kind, None, payload);
            event.node_id = None;
            log.push(event);
        };
        on_run(EventKind::RunHalted, json!({ "reason": "cancelled" }));
        on_run(EventKind::CommandIssued, json!({ "command": "reopen_run" }));
        let run = project(&log).unwrap();
        assert_eq!(
            rows(&run),
            [(1, NodeStatus::Completed), (2, NodeStatus::Interrupted)]
        );
    }
}
