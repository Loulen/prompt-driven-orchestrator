//! The laps a node was skipped at because its branch was not taken: a member of
//! a bounded loop runs some laps and is skipped at others (CORE-750). A skipped
//! lap delivers nothing; the laps completed before it still do, after the loop.

use std::collections::{BTreeMap, HashMap};

use super::{IterationInfo, NodeState, NodeStatus, RunState};

/// Node id -> its skipped laps, each with why. Internal to the projection,
/// never on the wire: there, the lap reads `Skipped` and the node says
/// [`NodeState::pruned`] of its last one.
#[derive(Debug, Clone, Default)]
pub struct PrunedLaps(HashMap<String, BTreeMap<i64, Option<String>>>);

impl PrunedLaps {
    pub fn contains(&self, node_id: &str, lap: i64) -> bool {
        self.0.get(node_id).is_some_and(|l| l.contains_key(&lap))
    }

    fn reason(&self, node_id: &str, lap: i64) -> Option<String> {
        self.0.get(node_id)?.get(&lap)?.clone()
    }

    /// `lap` of `node_id` runs, or its skip was taken back.
    pub fn forget(&mut self, node_id: &str, lap: i64) {
        if let Some(laps) = self.0.get_mut(node_id) {
            laps.remove(&lap);
        }
    }

    /// `node_id` left the state, its history with it.
    pub fn forget_node(&mut self, node_id: &str) {
        self.0.remove(node_id);
    }
}

impl RunState {
    /// Skip `node_id` at `lap`: its branch was not taken. The laps it completed
    /// before stay in its history. No effect on a node at work or already past
    /// that lap: the skip was decided on an older state of the Run.
    pub fn prune(&mut self, node_id: &str, lap: i64, reason: Option<String>, ts: &str) {
        let node = match self.nodes.get_mut(node_id) {
            Some(node) if !node.status.is_settled_complete() || node.iter >= lap => return,
            Some(node) => node,
            None => self
                .nodes
                .entry(node_id.to_string())
                .or_insert_with(|| NodeState::settled(node_id, lap, NodeStatus::Skipped, ts)),
        };
        if node.iter < lap {
            let row = IterationInfo::settled(lap, NodeStatus::Skipped, ts);
            node.iterations.push(row);
            node.iter = lap;
            node.status = NodeStatus::Skipped;
            node.started_at = Some(ts.to_string());
            node.completed_at = Some(ts.to_string());
        }
        node.pruned = true;
        node.skip_reason.clone_from(&reason);
        let laps = self.pruned_laps.0.entry(node_id.to_string()).or_default();
        laps.insert(lap, reason);
    }

    /// Take back the last skip of `node_id`, a branch not taken: that lap may run
    /// again. The node reads as it did before it, or as not run.
    pub fn take_back_skip(&mut self, node_id: &str) {
        let Some(node) = self.nodes.get_mut(node_id) else {
            return;
        };
        let lap = node.iter;
        self.pruned_laps.forget(node_id, lap);
        node.iterations.retain(|row| row.iter != lap);
        if !node.reads_its_last_row() {
            self.nodes.remove(node_id);
            self.invalidated.insert(node_id.to_string());
            return;
        }
        node.pruned = self.pruned_laps.contains(node_id, node.iter);
        node.skip_reason = self.pruned_laps.reason(node_id, node.iter);
    }

    /// Was `node_id` skipped at `lap` because its branch was not taken?
    pub fn is_pruned_at(&self, node_id: &str, lap: i64) -> bool {
        self.pruned_laps.contains(node_id, lap)
            || self
                .nodes
                .get(node_id)
                .is_some_and(|node| node.pruned && node.iter == lap)
    }

    /// The completed laps of `node_id` its consumers may read: the ones a Retry
    /// kept, then the ones in its history. A lap skipped because its branch was
    /// not taken counts only for a node that has nothing else to read.
    pub fn completed_laps(&self, node_id: &str) -> impl Iterator<Item = &IterationInfo> {
        let delivers = self.has_delivered(node_id);
        let history = self.nodes.get(node_id).into_iter().flat_map(move |node| {
            let skipped = move |lap: i64| delivers && self.is_pruned_at(&node.node_id, lap);
            node.iterations.iter().filter(move |lap| !skipped(lap.iter))
        });
        self.invalidated
            .kept_laps(node_id)
            .iter()
            .chain(history)
            .filter(|lap| lap.status.is_settled_complete())
    }

    /// Has `node_id` a completed lap to read, one it was not skipped at?
    fn has_delivered(&self, node_id: &str) -> bool {
        !self.invalidated.kept_laps(node_id).is_empty()
            || self.nodes.get(node_id).is_some_and(|node| {
                node.iterations.iter().any(|lap| {
                    lap.status.is_settled_complete() && !self.is_pruned_at(node_id, lap.iter)
                })
            })
    }

    /// Does `node_id` deliver nothing because its branch was not taken
    /// ([`RunState::is_pruned`])? A lap it completed before that skip still
    /// delivers after its loop.
    pub fn delivers_nothing(&self, node_id: &str) -> bool {
        self.is_pruned(node_id) && !self.has_delivered(node_id)
    }

    /// The lap of `node_id` that a node after its loop reads: its last one, or
    /// the last it completed when it was skipped since.
    pub fn delivered_lap(&self, node_id: &str) -> i64 {
        let last = self.nodes.get(node_id).map_or(1, |node| node.iter);
        if self.is_pruned(node_id) {
            return self.latest_completed_iter(node_id).unwrap_or(last);
        }
        last
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::{Event, EventKind, RESET_NODES};
    use crate::domain::projection::project;
    use serde_json::{json, Value};

    fn event(kind: EventKind, node: Option<&str>, iter: Option<i64>, payload: Value) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-01-01T00:00:00Z".into(),
            kind,
            node_id: node.map(str::to_string),
            iter,
            payload: Some(payload),
        }
    }

    fn started(lap: i64) -> Event {
        event(EventKind::NodeStarted, Some("b"), Some(lap), json!({}))
    }

    fn completed(lap: i64) -> Event {
        event(EventKind::NodeCompleted, Some("b"), Some(lap), json!({}))
    }

    fn skipped(lap: i64) -> Event {
        let source = super::super::AUTO_SKIP_UNREACHABLE_SOURCE;
        let why =
            json!({ "source": source, "skipped": true, "reason": format!("no spec at {lap}") });
        event(EventKind::NodeCompleted, Some("b"), Some(lap), why)
    }

    fn run(events: Vec<Event>) -> RunState {
        let begin = event(
            EventKind::RunStarted,
            None,
            None,
            json!({ "pipeline": "p" }),
        );
        project(&[vec![begin], events].concat()).unwrap()
    }

    fn rows(run: &RunState) -> Vec<(i64, NodeStatus)> {
        let rows = &run.nodes["b"].iterations;
        rows.iter().map(|r| (r.iter, r.status.clone())).collect()
    }

    fn read_after_the_loop(run: &RunState) -> Vec<i64> {
        run.completed_laps("b").map(|lap| lap.iter).collect()
    }

    use NodeStatus::{Completed, Running, Skipped};

    #[test]
    fn a_skip_at_a_later_lap_adds_that_lap_and_the_one_before_still_delivers() {
        let run = run(vec![started(1), completed(1), skipped(2)]);
        let node = &run.nodes["b"];
        assert_eq!((node.iter, &node.status, node.pruned), (2, &Skipped, true));
        assert_eq!(node.skip_reason.as_deref(), Some("no spec at 2"));
        assert_eq!(rows(&run), [(1, Completed), (2, Skipped)]);
        assert_eq!(read_after_the_loop(&run), [1]);
        assert_eq!(run.delivered_lap("b"), 1);
        assert!(run.is_pruned("b") && !run.delivers_nothing("b"));
    }

    #[test]
    fn a_node_skipped_at_every_lap_delivers_nothing() {
        let run = run(vec![skipped(1), skipped(2)]);
        assert_eq!(rows(&run), [(1, Skipped), (2, Skipped)]);
        assert!(run.delivers_nothing("b"));
    }

    #[test]
    fn a_lap_that_runs_after_a_skipped_one_says_nothing_of_the_skip() {
        let run = run(vec![skipped(1), started(2), completed(2)]);
        let node = &run.nodes["b"];
        assert_eq!((node.pruned, node.skip_reason.as_deref()), (false, None));
        assert!(run.is_pruned_at("b", 1) && !run.is_pruned_at("b", 2));
        assert_eq!(read_after_the_loop(&run), [2]);
    }

    /// Decided on an older state of the Run than the one it lands on.
    #[test]
    fn a_skip_of_a_lap_at_work_or_done_changes_nothing() {
        let at_work = run(vec![started(1), skipped(1)]);
        assert_eq!(rows(&at_work), [(1, Running)]);
        assert!(!at_work.is_pruned("b"));

        let done = run(vec![started(2), completed(2), skipped(1), skipped(2)]);
        assert_eq!(rows(&done), [(2, Completed)]);
        assert!(!done.is_pruned("b"));
    }

    #[test]
    fn a_skip_taken_back_leaves_the_node_as_it_was_before_it() {
        let back = || {
            let mut command = json!({ "kind": "force_route" });
            command[RESET_NODES] = json!(["b"]);
            event(EventKind::CommandIssued, None, None, command)
        };
        let ran = run(vec![started(1), completed(1), skipped(2), back()]);
        assert_eq!(rows(&ran), [(1, Completed)]);
        assert!(!ran.is_pruned("b") && !ran.is_pruned_at("b", 2));

        let twice = run(vec![skipped(1), skipped(2), back()]);
        let node = &twice.nodes["b"];
        assert_eq!(node.skip_reason.as_deref(), Some("no spec at 1"));
        assert!(twice.is_pruned("b"));

        assert!(!run(vec![skipped(1), back()]).nodes.contains_key("b"));
    }

    #[test]
    fn a_reset_from_the_skipped_lap_keeps_what_the_node_completed_before() {
        let reset = event(
            EventKind::NodeInvalidated,
            Some("b"),
            None,
            json!({ "from_lap": 2 }),
        );
        let run = run(vec![started(1), completed(1), skipped(2), reset]);
        assert!(!run.nodes.contains_key("b"));
        assert_eq!(read_after_the_loop(&run), [1]);
        assert!(!run.is_pruned_at("b", 2));
    }
}
