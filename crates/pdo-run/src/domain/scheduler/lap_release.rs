//! What the end of a node releases in the lap in progress of a bounded loop: the
//! joins whose last feeder died, the members late by a lap.

use super::*;
use pdo_pipeline::domain::pipeline::{LoopKind, LoopRegion};

/// What the end of `completed` released in the bounded loops it is a member of,
/// or feeds: the nodes that waited for a feeder that can no longer run in the
/// lap in progress, and the members that were still on an earlier lap when an
/// edge of this one fired into them. The edges of their ended producers are
/// replayed into them alone, as [`released_by_pruning`] does; one that must
/// still wait is not started. Call it on the Run as the routing of `completed`
/// left it.
pub fn released_in_lap(
    pipeline: &PipelineDef,
    run_state: &RunState,
    completed: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    let feeds = |region: &LoopRegion| {
        let mut edges = pipeline.edges.iter();
        edges.any(|e| e.source.node == completed && is_member(region, &e.target.node))
    };
    let mut actions = Vec::new();
    for region in &pipeline.loops {
        if region.kind == LoopKind::Bounded && (is_member(region, completed) || feeds(region)) {
            for action in laps.released(region) {
                if !actions.contains(&action) {
                    actions.push(action);
                }
            }
        }
    }
    actions
}

impl<'a> Laps<'a> {
    /// What starts now in `region`, or right after it ([`released_in_lap`]).
    fn released(&self, region: &LoopRegion) -> Vec<SchedulerAction> {
        let (pipeline, run_state) = (self.pipeline, self.run_state);
        let (fields, vars) = (self.frontmatter_by_node, self.vars);
        let lap = lap_in_progress(pipeline, run_state, region);
        let empty = HashMap::new();
        let mut actions = Vec::new();
        for target in self.waiting(region, lap) {
            let mut routed = Vec::new();
            for producer in self.producers(region, lap, target) {
                let own = fields.get(producer).unwrap_or(&empty);
                let only = Some(target);
                let from_outside = !is_member(region, producer);
                for mut action in
                    route_outgoing_edges(pipeline, run_state, producer, vars, own, fields, only)
                {
                    // A producer outside the loop counts no lap: this one runs.
                    if let SchedulerAction::Spawn { node_id, iter } = &mut action {
                        if from_outside && is_member(region, node_id) {
                            *iter = lap;
                        }
                    }
                    routed.push(action);
                }
            }
            // Feeders that ended on several laps: the target runs the latest.
            let latest = routed.iter().filter_map(lap_started).max();
            routed.retain(|a| lap_started(a).is_none() || lap_started(a) == latest);
            actions.extend(routed);
            if !is_member(region, target) {
                // The exits an exhausted loop or a collection takes on its own.
                let into_target = |a: &SchedulerAction| match a {
                    SchedulerAction::Spawn { node_id, .. } => node_id == target,
                    // With the list of the items it starts.
                    SchedulerAction::CollectionStarted { entry, .. } => entry == target,
                    _ => false,
                };
                let left = replay_left_loops(pipeline, run_state, fields, vars);
                let fired = replay_fired_barriers(pipeline, run_state, fields, vars);
                actions.extend(left.into_iter().chain(fired).filter(into_target));
            }
        }
        actions
    }

    /// The nodes that may have waited for a member of `region`: the members
    /// behind `lap`, and the nodes it feeds that never ran. Not `End`, evaluated
    /// again after each completion ([`end_reached_action`]), nor a `loop` or a
    /// `switch`, which no session runs, nor a collection with its list: it starts
    /// all its items, not one lap ([`released_collections`]).
    fn waiting(&self, region: &LoopRegion, lap: i64) -> Vec<&'a str> {
        let entry = entry(self.pipeline, region);
        self.pipeline
            .nodes
            .iter()
            .filter(|n| {
                !matches!(
                    n.node_type,
                    NodeType::Start | NodeType::End | NodeType::Loop | NodeType::Switch
                )
            })
            .map(|n| n.id.as_str())
            .filter(|id| {
                !crate::domain::loop_region::collection_region_for_member(self.pipeline, id)
                    .is_some_and(|region| is_fed(*self, region))
            })
            .filter(|id| {
                let node = self.run_state.nodes.get(*id);
                if is_member(region, id) {
                    return entry != Some(id)
                        && node.is_none_or(|n| n.status.is_settled_complete() && n.iter < lap);
                }
                let mut feeders = self.pipeline.edges.iter().filter(|e| e.target.node == *id);
                node.is_none() && feeders.any(|e| is_member(region, &e.source.node))
            })
            .collect()
    }

    /// The ended nodes whose edge may start `target` now. Of the members, those
    /// that ran `lap`; or, when `lap` cannot lead to `target`, those that ran one
    /// it has not: any lap for a node after the loop. A forced route already
    /// started its target, waiting for nobody; one into a collection is owed
    /// ([`owed_by_forced_routes`]).
    fn producers(&self, region: &LoopRegion, lap: i64, target: &str) -> Vec<&'a str> {
        let to_come = self.still_to_come(region, lap, None).contains(target);
        let ran = self.run_state.nodes.get(target).map_or(0, |n| n.iter);
        let from = if to_come { lap } else { ran + 1 };
        let mut producers: Vec<&str> = self
            .pipeline
            .edges
            .iter()
            .filter(|e| e.target.node == target && e.source.node != target)
            .map(|e| e.source.node.as_str())
            .filter(|id| {
                self.has_ended(id)
                    && !self.run_state.forced_routes.contains_key(*id)
                    && (!is_member(region, id) || self.settled_at(id, from))
            })
            .collect();
        producers.sort_unstable();
        producers.dedup();
        producers
    }
}

/// The lap `action` starts a node at.
fn lap_started(action: &SchedulerAction) -> Option<i64> {
    match action {
        SchedulerAction::Spawn { iter, .. } => Some(*iter),
        _ => None,
    }
}
