//! What a `force_route` changes for the nodes not launched yet (ADR-0011): the
//! route is what its source fires, in place of its `when:` edges.

use super::*;
use crate::domain::loop_region::{bounded_region_for_member, bounded_region_reentered_by_edge};
use crate::domain::on_demand::{edge_counts, is_unlaunched};
use pdo_pipeline::domain::pipeline::{EdgeDef, LoopKind, LoopRegion};

/// The edges `source`, a node that settled, fired when it last ended: those into
/// the target of its forced route when it has one, those its `when:` let through
/// otherwise, with the « limit reached » edge its loop follows.
pub(super) fn edges_fired_by<'a>(
    pipeline: &'a PipelineDef,
    run_state: &'a RunState,
    source: &str,
    frontmatter_by_node: &'a HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &'a HashMap<String, serde_yaml::Value>,
) -> Vec<&'a EdgeDef> {
    let from_source = pipeline.edges.iter().filter(|e| e.source.node == source);
    if let Some(target) = run_state.forced_routes.get(source) {
        return from_source.filter(|e| e.target.node == *target).collect();
    }
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    let limits = from_source.clone().filter(|e| e.limit);
    let mut fired = let_through(laps, source);
    fired.extend(limits.filter(|e| laps.follows_the_limit(e)));
    fired
}

/// The edges the `when:` of `source` let through when it last ended.
pub(super) fn let_through<'a>(laps: Laps<'a>, source: &str) -> Vec<&'a EdgeDef> {
    let (pipeline, run_state) = (laps.pipeline, laps.run_state);
    // Skipped at every lap so far: it fired nothing.
    if run_state.delivers_nothing(source) {
        return Vec::new();
    }
    let empty = HashMap::new();
    let fields = laps.frontmatter_by_node.get(source).unwrap_or(&empty);
    let_through_on(pipeline, run_state, source, fields, laps.vars)
}

/// The same, on the `fields` that `source` just wrote.
pub(super) fn let_through_on<'a>(
    pipeline: &'a PipelineDef,
    run_state: &RunState,
    source: &str,
    fields: &HashMap<String, serde_yaml::Value>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<&'a EdgeDef> {
    let edges = pipeline.edges.iter();
    let outgoing: Vec<&EdgeDef> = edges.filter(|e| e.source.node == source).collect();
    let iter = run_state.delivered_lap(source);
    let vars = vars_read_by(pipeline, run_state, source, vars);
    edge_router::fired_edges(&outgoing, fields, &vars, iter)
}

/// Can a route forced to `node_id`, not launched yet, still arrive, whatever the
/// edges into it say (it may have none from the source)? Forced from a node:
/// once the node has settled, or while it still can. Forced from a bounded loop:
/// while one of its members can still settle or is due in the lap in progress;
/// once the loop left, [`taken_by`] says whether it took the route.
///
/// Until the launch is on the log, a pruning pass must not take the target for a
/// branch not taken: a pruned node is settled, so the route would launch nothing.
/// But a route that can never arrive must not hide the `unrouted` park
/// (ADR-0011), nor one forced from a legacy `loop` or `switch` node, which the
/// end of the Run does not replay.
pub(super) fn a_forced_route_leads_to(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> bool {
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    let mut routes = run_state.forced_routes.iter();
    routes.any(|(source, target)| target == node_id && arrives(laps, source, node_id))
}

/// Can the route forced from `source` to `target` still arrive, or did it?
pub(super) fn arrives(laps: Laps<'_>, source: &str, target: &str) -> bool {
    let (pipeline, fields, vars) = (laps.pipeline, laps.frontmatter_by_node, laps.vars);
    // Without the route itself, or a source only `target` leads to would keep it
    // alive, and be kept alive by it.
    let mut run = laps.run_state.clone();
    run.forced_routes.remove(source);
    let can_settle = |id: &str| can_settle(pipeline, &run, id, fields, vars, &mut HashSet::new());
    if let Some(node) = pipeline.nodes.iter().find(|n| n.id == source) {
        return !matches!(node.node_type, NodeType::Loop | NodeType::Switch) && can_settle(source);
    }
    let Some(region) = bounded_region(pipeline, source) else {
        return false;
    };
    let to_come = |m: &String| {
        let settled = run
            .node_status(m)
            .is_some_and(|status| status.is_settled_complete());
        !settled && can_settle(m)
    };
    region.members.iter().any(to_come)
        || Laps::new(pipeline, &run, fields, vars).a_member_is_due(region)
        || taken_by(laps, source, target).is_some()
}

/// The nodes that took a route forced to `target`. All the members that closed
/// the lap of a loop: whichever is routed, the same list is read.
pub(super) fn forced_producers(laps: Laps<'_>, target: &str) -> Vec<String> {
    let routes = laps.run_state.forced_routes.iter();
    let mut producers: Vec<String> = routes
        .filter(|(_, to)| *to == target)
        .flat_map(|(source, _)| takers(laps, source, target))
        .collect();
    producers.sort_unstable();
    producers
}

/// Is a route forced to `target` still to be taken?
pub(super) fn a_forced_route_is_to_come(laps: Laps<'_>, target: &str) -> bool {
    laps.run_state.forced_routes.iter().any(|(source, to)| {
        to == target && taken_by(laps, source, target).is_none() && arrives(laps, source, target)
    })
}

/// What the route forced from `source`, a node or a bounded loop, to `target`
/// launches once nothing else that leads there is still to come: the end of the
/// Run, every item of a collection, or the node. The route stands in for the
/// condition of an edge, not for the wait; what ends the wait launches the target
/// in its turn ([`owed_by_forced_routes`], [`forced_end`]).
/// `producer` is the node whose completion takes the route, with its frontmatter.
pub(super) fn launch_forced(
    laps: Laps<'_>,
    source: &str,
    target: &str,
    producer: (&str, &HashMap<String, serde_yaml::Value>),
) -> Vec<SchedulerAction> {
    let (pipeline, run_state) = (laps.pipeline, laps.run_state);
    if let Some(region) = collection_started_at(pipeline, source, target) {
        return handle_collection_entry(laps, region, Some(producer), &[]);
    }
    let has_started = ran_its_lap(laps, source, target);
    let is_to_come = || a_new_lap_is_to_come(laps, source, target);
    let is_held = || !held_by(laps, target, Some(source), &[]).is_empty();
    if !has_started && (is_to_come() || is_held()) {
        return Vec::new();
    }
    if is_end(pipeline, target) {
        return vec![SchedulerAction::Complete];
    }
    // A member of a loop runs its lap in progress: a Retry may have opened it, and
    // the back-edge of an earlier lap is dropped as stale.
    let region = bounded_region_for_member(pipeline, target).filter(|_| !has_started);
    vec![SchedulerAction::Spawn {
        node_id: target.to_string(),
        iter: region.map_or(1, |region| lap_in_progress(pipeline, run_state, region)),
    }]
}

/// Has `target` run what a route forced from `source` asks of it? Not when both are
/// in one loop, and `target` ended an earlier lap than the one in progress.
pub(super) fn ran_its_lap(laps: Laps<'_>, source: &str, target: &str) -> bool {
    let Some(node) = laps.run_state.nodes.get(target) else {
        return false;
    };
    shared_region(laps.pipeline, source, target).is_none_or(|region| {
        !node.status.is_settled_complete()
            || node.iter >= lap_in_progress(laps.pipeline, laps.run_state, region)
    })
}

/// Has `source` yet to end the lap in progress of the loop it shares with `target`,
/// which ran an earlier one? The route it took then does not start that lap.
fn a_new_lap_is_to_come(laps: Laps<'_>, source: &str, target: &str) -> bool {
    let region = shared_region(laps.pipeline, source, target);
    laps.run_state.nodes.contains_key(target)
        && region.is_some_and(|region| {
            let lap = lap_in_progress(laps.pipeline, laps.run_state, region);
            !laps.settled_at(source, lap)
        })
}

/// The end of the Run a route forced to `End` asks for, once nothing that leads
/// there is still to come. `targets` are the nodes that what was just decided led
/// to: any other completion says nothing of `End`.
pub(super) fn forced_end(laps: Laps<'_>, targets: &[&str]) -> Option<SchedulerAction> {
    let mut routes = laps.run_state.forced_routes.iter();
    let arrived = routes.any(|(source, target)| {
        targets.contains(&target.as_str())
            && is_end(laps.pipeline, target)
            && taken_by(laps, source, target).is_some()
            && held_by(laps, target, Some(source), &[]).is_empty()
    });
    arrived.then_some(SchedulerAction::Complete)
}

/// Does a route lead to `target`, whether it was taken or not?
pub(super) fn is_forced(run_state: &RunState, target: &str) -> bool {
    run_state.forced_routes.values().any(|to| to == target)
}

pub(super) fn is_start(pipeline: &PipelineDef, id: &str) -> bool {
    let mut nodes = pipeline.nodes.iter();
    nodes.any(|n| n.id == id && n.node_type == NodeType::Start)
}

pub(super) fn is_end(pipeline: &PipelineDef, id: &str) -> bool {
    let mut nodes = pipeline.nodes.iter();
    nodes.any(|n| n.id == id && n.node_type == NodeType::End)
}

/// The launches the forced routes already taken still owe: their source ended, or
/// their loop left by them, while something else led to the target, or before a
/// Retry reset it. Nothing routes that source again, so its target is launched
/// here, once nothing else that leads to it is still to come. `End` is evaluated
/// apart ([`forced_end`], [`end_reached_action`]).
pub fn owed_by_forced_routes(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    let mut owed: Vec<(&str, &str, String)> = run_state
        .forced_routes
        .iter()
        .map(|(source, target)| (source.as_str(), target.as_str()))
        .filter(|(source, target)| !ran_its_lap(laps, source, target) && !is_end(pipeline, target))
        .filter_map(|(source, target)| Some((target, source, taken_by(laps, source, target)?)))
        .collect();
    owed.sort_unstable();
    owed.dedup_by_key(|(target, ..)| *target);
    let empty = HashMap::new();
    let launch = |(target, source, producer): (&str, &str, String)| {
        let fields = frontmatter_by_node.get(&producer).unwrap_or(&empty);
        launch_forced(laps, source, target, (&producer, fields))
    };
    owed.into_iter().flat_map(launch).collect()
}

/// The node that took the route forced from `source` to `target`, whether or not
/// that launched it yet: `source` once ended, or the member that closed the last
/// lap of the bounded loop `source`.
pub(super) fn taken_by(laps: Laps<'_>, source: &str, target: &str) -> Option<String> {
    takers(laps, source, target).into_iter().next()
}

/// [`taken_by`], with every member that closed the last lap.
pub(super) fn takers(laps: Laps<'_>, source: &str, target: &str) -> Vec<String> {
    let run_state = laps.run_state;
    if run_state.forced_routes.get(source).map(String::as_str) != Some(target) {
        return Vec::new();
    }
    let mut status = run_state.node_status(source).into_iter();
    if status.any(|status| status.is_settled_complete()) {
        if a_new_lap_is_to_come(laps, source, target) {
            return Vec::new();
        }
        return vec![source.to_string()];
    }
    let Some(region) = bounded_region(laps.pipeline, source) else {
        return Vec::new();
    };
    let closing = closing_members(laps, region).into_iter();
    closing.map(|(member, _)| member.node_id.clone()).collect()
}

pub(super) fn bounded_region<'a>(pipeline: &'a PipelineDef, id: &str) -> Option<&'a LoopRegion> {
    let mut regions = pipeline.loops.iter();
    regions.find(|r| r.id == id && r.kind == LoopKind::Bounded)
}

/// Did the loop of `src` leave for `target`, by a route forced from one of its
/// members, at a lap `src` did not run and never will: no member is still to come
/// in that lap, nor opens another one? The back-edge `src` fired at its own lap
/// is spent.
pub(super) fn left_behind_by_a_route(laps: Laps<'_>, src: &str, target: &str) -> bool {
    let Some(region) = bounded_region_for_member(laps.pipeline, src) else {
        return false;
    };
    let lap = lap_in_progress(laps.pipeline, laps.run_state, region);
    let routes = &laps.run_state.forced_routes;
    let left = region
        .members
        .iter()
        .any(|m| routes.get(m).is_some_and(|to| to == target) && laps.settled_at(m, lap));
    let last_lap = effective_region_max_iter(laps.run_state, region, laps.vars);
    left && laps.has_ended(src)
        && !laps.settled_at(src, lap)
        && laps.still_to_come(region, lap, None).is_empty()
        && (lap >= last_lap || closing_members(laps, region).is_empty())
}

/// Has `node_id` settled, or can it still? A node the Run started can. One it
/// never started must not be dead, nor wait for a node that will never run: an
/// on-demand node not launched, or one fed by such nodes alone, which
/// [`is_node_dead`] does not call dead.
fn can_settle(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
    visiting: &mut HashSet<String>,
) -> bool {
    if run_state.nodes.contains_key(node_id) {
        return true;
    }
    let is_dead = |id: &str| {
        let mut seen = HashSet::new();
        is_node_dead(
            pipeline,
            run_state,
            id,
            frontmatter_by_node,
            vars,
            &mut seen,
        )
    };
    if is_unlaunched(pipeline, run_state, node_id)
        || is_dead(node_id)
        || !visiting.insert(node_id.to_string())
    {
        return false;
    }
    // What holds its launch, as for any convergence: neither its own edge, nor
    // the back-edge of its loop.
    let feeders: Vec<&EdgeDef> = pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id && e.source.node != node_id)
        .filter(|e| bounded_region_reentered_by_edge(pipeline, &e.source.node, node_id).is_none())
        .collect();
    let counted: Vec<&str> = feeders
        .iter()
        .filter(|e| edge_counts(pipeline, run_state, e))
        .map(|e| e.source.node.as_str())
        .collect();
    let can = (feeders.is_empty() || !counted.is_empty())
        && counted.iter().all(|src| {
            is_dead(src)
                || can_settle(
                    pipeline,
                    run_state,
                    src,
                    frontmatter_by_node,
                    vars,
                    visiting,
                )
        });
    visiting.remove(node_id);
    can
}
