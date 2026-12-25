//! The laps of a Run that hold a session: what every reader of liveness
//! probes, and what the guards of a session read. A collection runs several
//! laps of one node at once, which the node's own status and `iter` never
//! tell.

use super::{NodeState, NodeStatus, RunState};

/// A lap of a node that holds a session: `Running` or `AwaitingUser`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LapAtWork {
    pub node_id: String,
    pub iter: i64,
    pub status: NodeStatus,
}

impl RunState {
    /// Every lap of this Run that holds a session, by node then lap.
    pub fn laps_at_work(&self) -> Vec<LapAtWork> {
        let mut laps: Vec<LapAtWork> = self
            .nodes
            .values()
            .flat_map(NodeState::laps_at_work)
            .collect();
        laps.sort_by(|a, b| (&a.node_id, a.iter).cmp(&(&b.node_id, b.iter)));
        laps
    }
}

impl NodeState {
    /// The laps of this node that hold a session, by lap: each says so in its
    /// own row. The node's status speaks only for a lap that has no row. The
    /// lap a `waiting` node waits to start holds none, though a throttled
    /// Restart leaves its row `running` (CORE-527).
    pub fn laps_at_work(&self) -> Vec<LapAtWork> {
        let waits_to_start = |iter: i64| self.status == NodeStatus::Waiting && iter == self.iter;
        let rows = self
            .iterations
            .iter()
            .filter(|row| !waits_to_start(row.iter))
            .map(|row| (row.iter, &row.status));
        let without_row = (!self.iterations.iter().any(|row| row.iter == self.iter))
            .then_some((self.iter, &self.status));
        let mut laps: Vec<LapAtWork> = rows
            .chain(without_row)
            .filter(|(_, status)| status.holds_session())
            .map(|(iter, status)| LapAtWork {
                node_id: self.node_id.clone(),
                iter,
                status: status.clone(),
            })
            .collect();
        laps.sort_by_key(|lap| lap.iter);
        laps
    }

    /// Whether lap `iter` of this node holds a session.
    pub fn lap_is_at_work(&self, iter: i64) -> bool {
        self.laps_at_work().iter().any(|lap| lap.iter == iter)
    }

    /// The status of lap `iter`: its own row's, else the node's when it is at
    /// that lap.
    pub fn lap_status(&self, iter: i64) -> Option<&NodeStatus> {
        self.iterations
            .iter()
            .find(|row| row.iter == iter)
            .map(|row| &row.status)
            .or_else(|| (self.iter == iter).then_some(&self.status))
    }

    /// The lap a Start opens: the one after the node's, or the node's own when
    /// its launch failed before it started (`Interrupted`, no row: CORE-684).
    pub fn next_start_iter(&self) -> i64 {
        let has_row = self.iterations.iter().any(|row| row.iter == self.iter);
        if self.status == NodeStatus::Interrupted && !has_row {
            self.iter
        } else {
            self.iter + 1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::{Event, EventKind};
    use crate::domain::projection::project;
    use serde_json::json;
    use NodeStatus::{AwaitingUser, Running};

    fn ev(kind: EventKind, iter: Option<i64>, payload: serde_json::Value) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-12-25T00:00:00Z".into(),
            kind,
            node_id: iter.map(|_| "item".into()),
            iter,
            payload: Some(payload),
        }
    }

    /// The laps at work of `item`, in a collection of three, after `events`.
    fn at_work(events: &[(EventKind, i64)]) -> Vec<(i64, NodeStatus)> {
        let mut log = vec![
            ev(EventKind::RunStarted, None, json!({ "pipeline_name": "p" })),
            ev(
                EventKind::CollectionStarted,
                None,
                json!({ "region_id": "c", "total_items": 3, "entry": "item", "members": ["item"] }),
            ),
        ];
        log.extend(
            events
                .iter()
                .map(|(kind, iter)| ev(kind.clone(), Some(*iter), json!({}))),
        );
        project(&log)
            .unwrap()
            .laps_at_work()
            .into_iter()
            .map(|lap| (lap.iter, lap.status))
            .collect()
    }

    #[test]
    fn the_laps_at_work_are_the_rows_that_hold_a_session() {
        use EventKind::{
            NodeAwaitingUser as Asks, NodeCompleted as Done, NodeInterrupted as Dead,
            NodeStarted as Start, NodeWaiting as Waits,
        };
        type Case = (&'static str, Vec<(EventKind, i64)>, Vec<(i64, NodeStatus)>);
        let cases: Vec<Case> = vec![
            ("one lap", vec![(Start, 1)], vec![(1, Running)]),
            (
                "one lap that asks",
                vec![(Start, 1), (Asks, 1)],
                vec![(1, AwaitingUser)],
            ),
            ("done", vec![(Start, 1), (Done, 1)], vec![]),
            (
                "every lap of a collection",
                vec![(Start, 1), (Start, 2), (Start, 3), (Done, 2)],
                vec![(1, Running), (3, Running)],
            ),
            (
                "the last lap done, an earlier one still at work",
                vec![(Start, 1), (Start, 2), (Done, 2)],
                vec![(1, Running)],
            ),
            (
                "a lap relaunched behind a completed one: never the completed one",
                vec![(Start, 1), (Start, 2), (Done, 2), (Dead, 1), (Start, 1)],
                vec![(1, Running)],
            ),
            (
                "a throttled Restart leaves its row running: no session",
                vec![(Start, 1), (Waits, 1)],
                vec![],
            ),
            (
                "a lap waits for a slot, the others work",
                vec![(Start, 1), (Start, 2), (Waits, 3)],
                vec![(1, Running), (2, Running)],
            ),
        ];
        for (name, events, expected) in cases {
            assert_eq!(at_work(&events), expected, "{name}");
        }
    }

    #[test]
    fn a_start_opens_the_lap_whose_launch_failed_else_the_next_one() {
        use EventKind::{NodeCompleted as Done, NodeInterrupted as Dead, NodeStarted as Start};
        type Case = (&'static str, Vec<(EventKind, i64)>, i64);
        let cases: Vec<Case> = vec![
            ("first launch failed", vec![(Dead, 1)], 1),
            (
                "launch of lap 2 failed",
                vec![(Start, 1), (Done, 1), (Dead, 2)],
                2,
            ),
            ("lap 1 died at work", vec![(Start, 1), (Dead, 1)], 2),
            ("lap 1 done", vec![(Start, 1), (Done, 1)], 2),
        ];
        for (name, laps, expected) in cases {
            let mut log = vec![ev(
                EventKind::RunStarted,
                None,
                json!({ "pipeline_name": "p" }),
            )];
            log.extend(laps.into_iter().map(|(k, i)| ev(k, Some(i), json!({}))));
            let run = project(&log).unwrap();
            assert_eq!(run.nodes["item"].next_start_iter(), expected, "{name}");
        }
    }

    #[test]
    fn a_node_without_rows_speaks_for_its_lap() {
        let mut run = project(&[
            ev(EventKind::RunStarted, None, json!({ "pipeline_name": "p" })),
            ev(EventKind::NodeStarted, Some(1), json!({})),
        ])
        .unwrap();
        let node = run.nodes.get_mut("item").unwrap();
        node.iterations.clear();
        assert!(node.lap_is_at_work(1) && !node.lap_is_at_work(2));
        assert_eq!(node.lap_status(1), Some(&Running));
        assert_eq!(node.lap_status(2), None);
        node.status = NodeStatus::Completed;
        assert!(run.laps_at_work().is_empty());
    }
}
