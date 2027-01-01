//! What the end of a node releases beyond its own edges: the joins whose last
//! undecided branch it was, in the lap in progress of a bounded loop or out of
//! one, and the members late by a lap.

use super::*;
use crate::domain::loop_region::{bounded_region_for_member, bounded_region_reentered_by_edge};
use pdo_pipeline::domain::pipeline::{LoopKind, LoopRegion, NodeDef};

/// What the end of `completed` releases beyond its own edges: in the bounded
/// loops ([`released_in_lap`]), and among the nodes it could have started, those
/// that waited only for it to be decided. Its edge into them did not fire: the
/// ones that did are replayed. `End` is evaluated again after each completion
/// ([`end_reached_action`]), but for a route forced there that waited for
/// `completed`. Call it on the Run as the routing of `completed`
/// left it.
pub fn released_by_completion(
    pipeline: &PipelineDef,
    run_state: &RunState,
    completed: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let (by_node, run) = (frontmatter_by_node, run_state);
    let mut actions = released_in_lap(pipeline, run, completed, by_node, vars);
    let mut targets = unstarted_after(pipeline, run, &[completed]);
    let end = forced_end(Laps::new(pipeline, run, by_node, vars), &targets);
    targets.retain(|target| {
        let is_end = |n: &NodeDef| n.id == *target && n.node_type == NodeType::End;
        let region = bounded_region_for_member(pipeline, target);
        !pipeline.nodes.iter().any(is_end)
            && region.is_none_or(|r| entry(pipeline, r) == Some(*target))
    });
    for action in replayed_into(pipeline, run, &targets, by_node, vars) {
        if !actions.contains(&action) {
            actions.push(action);
        }
    }
    actions.extend(end);
    defer_end_for_started_nodes(pipeline, run, actions, by_node, vars)
}

/// The nodes the edges of `sources` lead to that never started, a `loop` or a
/// `switch` counting as started once it routed. Through one that did not, which
/// no session runs and nothing skips, what comes after it too.
pub(super) fn unstarted_after<'a>(
    pipeline: &'a PipelineDef,
    run_state: &RunState,
    sources: &[&str],
) -> Vec<&'a str> {
    let routes = |id: &str| {
        let mut nodes = pipeline.nodes.iter();
        nodes.any(|n| n.id == id && matches!(n.node_type, NodeType::Loop | NodeType::Switch))
    };
    let mut targets: Vec<&str> = Vec::new();
    let mut queue: Vec<&str> = sources.to_vec();
    while let Some(source) = queue.pop() {
        for edge in pipeline.edges.iter().filter(|e| e.source.node == source) {
            let target = edge.target.node.as_str();
            if !run_state.nodes.contains_key(target)
                && !run_state.switch_states.contains_key(target)
                && !(routes(target) && run_state.loop_states.contains_key(target))
                && !targets.contains(&target)
            {
                targets.push(target);
                if routes(target) {
                    queue.push(target);
                }
            }
        }
    }
    targets.sort_unstable();
    targets
}

/// What the ended producers of `targets`, nodes that never started, ask for into
/// them alone: their edges, and the exits an exhausted loop or a collection
/// takes on its own. A target that must still wait is not started.
pub(super) fn replayed_into(
    pipeline: &PipelineDef,
    run_state: &RunState,
    targets: &[&str],
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let (by_node, run) = (frontmatter_by_node, run_state);
    let empty = HashMap::new();
    let mut actions: Vec<SchedulerAction> = Vec::new();
    for target in targets {
        // A back-edge asks for a lap: its own completion decided it. What a forced
        // route starts comes apart ([`owed_by_forced_routes`], [`forced_end`]).
        let mut producers: Vec<&str> = pipeline
            .edges
            .iter()
            .filter(|e| e.target.node == *target && e.source.node != *target)
            .map(|e| e.source.node.as_str())
            .filter(|src| {
                bounded_region_reentered_by_edge(pipeline, src, target).is_none()
                    && !run.forced_routes.contains_key(*src)
                    && !run.delivers_nothing(src)
                    && run
                        .nodes
                        .get(*src)
                        .is_some_and(|n| n.status.is_settled_complete())
            })
            .collect();
        producers.sort_unstable();
        producers.dedup();
        for producer in producers {
            let fields = by_node.get(producer).unwrap_or(&empty);
            let only = Some(*target);
            actions.extend(route_outgoing_edges(
                pipeline, run, producer, vars, fields, by_node, only,
            ));
        }
        actions.extend(exits_into(pipeline, run, target, by_node, vars));
    }
    let mut once: Vec<SchedulerAction> = Vec::new();
    for action in actions {
        if !once.contains(&action) {
            once.push(action);
        }
    }
    once
}

/// The starts of `target` by the exits an exhausted loop or a collection takes
/// on its own.
fn exits_into(
    pipeline: &PipelineDef,
    run_state: &RunState,
    target: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let into_target = |a: &SchedulerAction| match a {
        SchedulerAction::Spawn { node_id, .. } => node_id == target,
        // With the list of the items it starts.
        SchedulerAction::CollectionStarted { entry, .. } => entry == target,
        _ => false,
    };
    let left = replay_left_loops(pipeline, run_state, frontmatter_by_node, vars);
    let fired = replay_fired_barriers(pipeline, run_state, frontmatter_by_node, vars);
    left.into_iter().chain(fired).filter(into_target).collect()
}

/// What the end of `completed` released in the bounded loops it is a member of,
/// or feeds: the nodes that waited for a feeder that can no longer run in the
/// lap in progress, and the members that were still on an earlier lap when an
/// edge of this one fired into them. The edges of their ended producers are
/// replayed into them alone, as [`released_by_pruning`] does; one that must
/// still wait is not started.
pub(super) fn released_in_lap(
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
                actions.extend(exits_into(pipeline, run_state, target, fields, vars));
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
    /// it has not: any lap for a node after the loop. The target of a forced
    /// route is started apart ([`owed_by_forced_routes`]).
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
                // Skipped at this lap, a member still delivers an earlier one after
                // the loop.
                let skipped = self.run_state.is_pruned(id);
                let delivers = leaves_its_loop(self.pipeline, id, target)
                    && !self.run_state.delivers_nothing(id);
                !self.run_state.forced_routes.contains_key(*id)
                    && ((skipped && delivers)
                        || (self.has_ended(id)
                            && (!is_member(region, id) || self.settled_at(id, from))))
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
