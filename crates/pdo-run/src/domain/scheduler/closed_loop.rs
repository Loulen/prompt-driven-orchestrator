//! A bounded loop closed by `end_region`: it starts no more laps, whatever laps it
//! is given. Only a forced route leaves it, so what is said of it names the node
//! to force that route from, and never its cap (CORE-749).

use super::left_loops::closing_members;
use super::*;

/// Was the bounded loop `region_id` closed by hand?
pub fn is_closed_loop(pipeline: &PipelineDef, run_state: &RunState, region_id: &str) -> bool {
    let mut loops = pipeline.loops.iter();
    let closed = run_state.loop_states.get(region_id);
    loops.any(|r| r.id == region_id && r.kind == pdo_pipeline::domain::pipeline::LoopKind::Bounded)
        && closed.is_some_and(|ls| ls.done)
}

/// Why laps given to the closed loop `region_id` start nothing, and how to go on
/// when one of its nodes still asks for another lap.
pub fn closed_loop_reason(
    pipeline: &PipelineDef,
    run_state: &RunState,
    region_id: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> String {
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    let mut regions = pipeline.loops.iter();
    let refused = regions
        .find(|r| r.id == region_id)
        .and_then(|region| closing_members(laps, region).into_iter().next());
    let way_out = refused
        .map(|(node, _)| format!(" {}", route_from(pipeline, &node.node_id)))
        .unwrap_or_default();
    format!("loop '{region_id}' is closed (end_region) and starts no more laps.{way_out}")
}

/// The park of a closed loop whose last verdict, given by `member` at lap `lap`,
/// leads to none of its `exit_edges`.
pub(super) fn closed_unrouted(
    pipeline: &PipelineDef,
    region_id: &str,
    member: &str,
    lap: i64,
    exit_edges: &str,
) -> String {
    format!(
        "ended — unrouted: loop '{region_id}' is closed (end_region) and no exit edge matched \
         at iter {lap}. Exit edges:\n{exit_edges}\n\
         It starts no more laps. {}",
        route_from(pipeline, member)
    )
}

fn route_from(pipeline: &PipelineDef, member: &str) -> String {
    format!(
        "Force the route from {} to the node that comes next, or to End (force_route).",
        named(pipeline, member)
    )
}

/// `'Review' (id r7Kq)`: the name the canvas shows, then the id a command takes.
/// The id alone when the node has no other name.
pub(super) fn named(pipeline: &PipelineDef, node_id: &str) -> String {
    let node = pipeline.nodes.iter().find(|n| n.id == node_id);
    match node.map(|n| n.name.as_str()) {
        Some(name) if !name.is_empty() && name != node_id => format!("'{name}' (id {node_id})"),
        _ => format!("'{node_id}'"),
    }
}
