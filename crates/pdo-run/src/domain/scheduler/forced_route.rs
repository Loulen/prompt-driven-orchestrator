//! What a `force_route` changes for the nodes not launched yet (ADR-0011): the
//! route is what its source fires, in place of its `when:` edges.

use super::*;
use crate::domain::loop_region::{bounded_region_for_member, bounded_region_reentered_by_edge};
use crate::domain::on_demand::{edge_counts, is_unlaunched};
use pdo_pipeline::domain::pipeline::{EdgeDef, LoopKind, LoopRegion};

/// The edges `source`, a node that settled, fired when it last ended: those into
/// the target of its forced route when it has one, those its `when:` let through
/// otherwise.
pub(super) fn edges_fired_by<'a>(
    pipeline: &'a PipelineDef,
    run_state: &RunState,
    source: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<&'a EdgeDef> {
    let from_source = pipeline.edges.iter().filter(|e| e.source.node == source);
    if let Some(target) = run_state.forced_routes.get(source) {
        return from_source.filter(|e| e.target.node == *target).collect();
    }
    let outgoing: Vec<&EdgeDef> = from_source.collect();
    let empty = HashMap::new();
    let fields = frontmatter_by_node.get(source).unwrap_or(&empty);
    let iter = run_state.nodes.get(source).map_or(1, |n| n.iter);
    let vars = vars_read_by(pipeline, run_state, source, vars);
    edge_router::fired_edges(&outgoing, fields, &vars, iter)
}

/// Can a route forced to `node_id`, not launched yet, still arrive, whatever the
/// edges into it say (it may have none from the source)? Forced from a node:
/// once the node has settled, or while it still can. Forced from a bounded loop:
/// while one of its members can still settle or is due in the lap in progress;
/// once the loop left, [`replay_left_loops`] says whether it took the route.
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
    let arrives = |source: &str| {
        // Without the route itself, or a source only `node_id` leads to would
        // keep it alive, and be kept alive by it.
        let mut run = run_state.clone();
        run.forced_routes.remove(source);
        let can_settle = |id: &str| {
            let mut visiting = HashSet::new();
            can_settle(pipeline, &run, id, frontmatter_by_node, vars, &mut visiting)
        };
        if let Some(node) = pipeline.nodes.iter().find(|n| n.id == source) {
            return !matches!(node.node_type, NodeType::Loop | NodeType::Switch)
                && can_settle(source);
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
            || Laps::new(pipeline, &run, frontmatter_by_node, vars).a_member_is_due(region)
            || taken_by_the_loop(
                pipeline,
                run_state,
                source,
                node_id,
                frontmatter_by_node,
                vars,
            )
    };
    let mut routes = run_state.forced_routes.iter();
    routes.any(|(source, target)| target == node_id && arrives(source))
}

/// The launches the forced routes already taken still owe: their source ended,
/// or their loop left by them, before a Retry reset the target. Nothing routes
/// that source again, so its target is launched here, once nothing else that
/// feeds it is still to come. `End` is evaluated apart ([`end_reached_action`]).
pub fn owed_by_forced_routes(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let is_end = |id: &str| {
        let mut nodes = pipeline.nodes.iter();
        nodes.any(|n| n.id == id && n.node_type == NodeType::End)
    };
    let taken = |source: &str, target: &str| {
        run_state
            .node_status(source)
            .is_some_and(|status| status.is_settled_complete())
            || taken_by_the_loop(
                pipeline,
                run_state,
                source,
                target,
                frontmatter_by_node,
                vars,
            )
    };
    let mut targets: Vec<&String> = run_state
        .forced_routes
        .iter()
        .filter(|(source, target)| {
            !run_state.nodes.contains_key(*target)
                && !is_end(target)
                && taken(source, target)
                && check_all_upstream_completed(
                    pipeline,
                    run_state,
                    target,
                    source,
                    frontmatter_by_node,
                    vars,
                )
        })
        .map(|(_, target)| target)
        .collect();
    targets.sort_unstable();
    targets.dedup();
    // A member of a loop runs its lap in progress: a Retry may have opened it,
    // and the back-edge of an earlier lap is dropped as stale.
    let launch = |target: &String| SchedulerAction::Spawn {
        node_id: target.clone(),
        iter: bounded_region_for_member(pipeline, target)
            .map_or(1, |region| lap_in_progress(pipeline, run_state, region)),
    };
    targets.into_iter().map(launch).collect()
}

/// Did the bounded loop `source` leave by its route forced to `target`?
fn taken_by_the_loop(
    pipeline: &PipelineDef,
    run_state: &RunState,
    source: &str,
    target: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> bool {
    bounded_region(pipeline, source).is_some()
        && replay_left_loops(pipeline, run_state, frontmatter_by_node, vars, Some(source))
            .iter()
            .any(|a| matches!(a, SchedulerAction::Spawn { node_id, .. } if node_id == target))
}

fn bounded_region<'a>(pipeline: &'a PipelineDef, id: &str) -> Option<&'a LoopRegion> {
    let mut regions = pipeline.loops.iter();
    regions.find(|r| r.id == id && r.kind == LoopKind::Bounded)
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

/// Did a person force a route out of the loop `region_id`, from one of its members
/// that ran or is at work? One that never runs leaves nothing: the loop still parks
/// the Run. (A route forced from the loop itself ends it, which parks nothing.)
pub fn left_by_a_forced_route(
    pipeline: &PipelineDef,
    run_state: &RunState,
    region_id: &str,
) -> bool {
    let region = pipeline.loops.iter().find(|r| r.id == region_id);
    region.is_some_and(|region| {
        let inside = |id: &String| region.members.contains(id);
        let mut routes = run_state.forced_routes.iter();
        let runs = |id: &String| run_state.nodes.contains_key(id) && !run_state.is_pruned(id);
        routes.any(|(from, target)| inside(from) && runs(from) && !inside(target))
    })
}
