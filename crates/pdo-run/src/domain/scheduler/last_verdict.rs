//! What the last lap of a loop that waits for a person ended on: the fields its
//! closing member wrote and the edges out of it read. The Run view says them in
//! its banner, instead of the diagnostic of the park.

use std::collections::BTreeMap;

use super::diagnostics::{when_fields, yaml_token};
use super::left_loops::closing_members;
use super::*;
use crate::domain::state::{PARK_REGION_ENDED_UNROUTED, PARK_REGION_EXHAUSTED};

/// The verdict of the loop `run_state` waits for: `{ verdict: FAIL }`. Empty when
/// it waits for no loop out of laps or closed by hand, or when its exits read
/// nothing the last lap wrote. Not the lap (`iter`), which the canvas counts.
pub fn last_verdict(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> BTreeMap<String, String> {
    let parks = [PARK_REGION_EXHAUSTED, PARK_REGION_ENDED_UNROUTED];
    let code = run_state.awaiting_reason_code.as_deref();
    let awaited = run_state.awaiting_region_id.as_deref();
    let mut regions = pipeline.loops.iter();
    let region = regions.find(|r| Some(r.id.as_str()) == awaited);
    let Some(region) = region.filter(|_| code.is_some_and(|c| parks.contains(&c))) else {
        return BTreeMap::new();
    };
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    let mut verdict = BTreeMap::new();
    for (closing, _) in closing_members(laps, region) {
        let Some(written) = frontmatter_by_node.get(&closing.node_id) else {
            continue;
        };
        let outgoing = pipeline.edges.iter();
        for edge in outgoing.filter(|e| e.source.node == closing.node_id) {
            let fields = edge_router::edge_fields(written, edge);
            for read in edge.when.as_ref().map(when_fields).unwrap_or_default() {
                let Some(value) = fields.get(&read).filter(|_| read != "iter") else {
                    continue;
                };
                // `review.verdict`, on an edge that carries several outputs.
                let mut ports = edge.source.ports.iter();
                let bare = ports.find_map(|p| read.strip_prefix(&format!("{p}.")));
                let name = bare.unwrap_or(&read).to_string();
                verdict.insert(name, yaml_token(value));
            }
        }
    }
    verdict
}
