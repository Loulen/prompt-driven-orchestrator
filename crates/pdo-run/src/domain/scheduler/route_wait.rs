//! Who the target of a forced route waits for, as the command that forces the
//! route says it (ADR draft-route-forcee-et-attente).

use super::*;
use crate::domain::loop_region::{bounded_region_for_member, collection_region_for_member};
use crate::domain::on_demand::holds_the_end;

/// The nodes the target of the route forced from `source` waits for, in the order
/// of the pipeline: those at work on a branch that leads to it, or that a failure
/// or a stop holds there; `source` too, when it has yet to end. A branch that
/// nobody plays yet is named by the node it is about to start. Empty once the
/// target started, or when the route can never arrive.
pub fn awaited_by_a_route(
    pipeline: &PipelineDef,
    run_state: &RunState,
    source: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<String> {
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    let Some(target) = run_state.forced_routes.get(source) else {
        return Vec::new();
    };
    let collection = collection_started_at(pipeline, source, target);
    if run_state.nodes.contains_key(target)
        || collection.is_some_and(|region| is_decided(laps, region, target))
        || run_state.delivers_nothing(source)
        || !arrives(laps, source, target)
    {
        return Vec::new();
    }
    let mut held = match collection {
        Some(region) => collection_held_by(laps, region, target, Some(source), &[]),
        None => held_by(laps, target, Some(source), &[]),
    };
    if taken_by(laps, source, target).is_none() {
        match bounded_region(pipeline, source) {
            Some(region) => held.extend(entry(pipeline, region)),
            None => held.push(source),
        }
    }
    nodes_that_hold(laps, held, target)
}

/// The nodes at work, or stopped, behind the producers `held` that `target` waits
/// for, in the order of the pipeline.
pub(super) fn nodes_that_hold(laps: Laps<'_>, mut held: Vec<&str>, target: &str) -> Vec<String> {
    let (pipeline, run_state) = (laps.pipeline, laps.run_state);
    // A `Start` that leads to `End` too: the Run waits for every node it launched.
    let every_node = held.iter().any(|id| is_start(pipeline, id))
        || (pipeline.wait_for_started_nodes && is_end(pipeline, target));
    held.retain(|id| !is_start(pipeline, id));
    let mut awaited: HashSet<&str> = HashSet::new();
    for feeder in held {
        awaited.extend(laps.holding(feeder, target));
    }
    if every_node {
        let nodes = run_state.nodes.values();
        awaited.extend(
            nodes
                .filter(|n| holds_the_end(n))
                .map(|n| n.node_id.as_str()),
        );
    }
    let nodes = pipeline.nodes.iter().map(|n| &n.id);
    nodes
        .filter(|id| awaited.contains(id.as_str()))
        .cloned()
        .collect()
}

/// Is the target of a forced route about to start, now or after a node at work or
/// ready to start? The person has routed the Run already: it is not parked to ask
/// for a route.
pub(super) fn a_forced_route_goes_on(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> bool {
    // One fed by `Start` too is started by the readiness sweep, after the routing.
    let ready = dispatcher::compute_ready_to_spawn(pipeline, run_state);
    let is_at_work = |id: &String| match run_state.nodes.get(id) {
        Some(node) => !node.status.is_settled_complete(),
        None => ready.iter().any(|r| r.node_id == *id),
    };
    let mut sources = run_state.forced_routes.keys();
    !owed_by_forced_routes(pipeline, run_state, frontmatter_by_node, vars).is_empty()
        || sources.any(|source| {
            awaited_by_a_route(pipeline, run_state, source, frontmatter_by_node, vars)
                .iter()
                .any(is_at_work)
        })
}

impl<'a> Laps<'a> {
    /// The nodes that hold `feeder` back from `target`: `feeder` when it started
    /// and has not ended, the members at work in its loop when it ended a lap, else
    /// what holds its own start. `feeder` alone when nothing before it is at work.
    fn holding(self, feeder: &'a str, target: &str) -> HashSet<&'a str> {
        let (pipeline, run_state) = (self.pipeline, self.run_state);
        let is_open = |id: &str| {
            let node = run_state.nodes.get(id);
            node.is_some_and(|n| !n.status.is_settled_complete() || holds_the_end(n))
        };
        let mut holding = HashSet::new();
        let mut seen = HashSet::from([target, feeder]);
        let mut queue = vec![feeder];
        while let Some(id) = queue.pop() {
            if is_open(id) {
                holding.insert(id);
            } else if run_state.nodes.contains_key(id) {
                let region = bounded_region_for_member(pipeline, id)
                    .or_else(|| collection_region_for_member(pipeline, id));
                let members = region.into_iter().flat_map(|r| &r.members);
                holding.extend(members.map(String::as_str).filter(|m| is_open(m)));
            } else {
                let before = held_by(self, id, None, &[]).into_iter();
                queue.extend(before.filter(|source| seen.insert(source)));
            }
        }
        if holding.is_empty() {
            holding.insert(feeder);
        }
        holding
    }
}
