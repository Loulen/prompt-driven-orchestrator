//! The nodes taken out of [`RunState::nodes`] to run again, and the laps they
//! had completed that stay readable as inputs (CORE-643). The scheduler reads a
//! node absent from `nodes` as not run, so a lap kept here is never taken for a
//! node done.

use std::collections::{HashMap, HashSet};

use super::{IterationInfo, NodeState, RunState};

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
