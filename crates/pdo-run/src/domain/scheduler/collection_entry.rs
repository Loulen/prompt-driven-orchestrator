//! The entry of a `kind: collection` region (ADR-0011): the fan-out of its list,
//! once every edge that feeds it is resolved.

use super::*;
use crate::domain::loop_region::{
    collection_entry, collection_fanout, collection_region_for_member,
};
use pdo_pipeline::domain::pipeline::{LoopKind, LoopRegion};

type Fields = HashMap<String, serde_yaml::Value>;

/// Fan the entry of `region` out, once per item of its list, if its entry is
/// ready: a convergence like any other (ADR-0082), it waits until each edge into
/// it fired or died, and the list is then read from the producer that carries it
/// ([`the_list`]). `completed` is the producer being routed, with its
/// frontmatter; `settled` the collections whose barrier fires in this very pass.
///
/// An empty list still emits `CollectionEmpty` + `CollectionDone` and fires the
/// barrier targets, so a vacuous region never stalls the Run.
///
/// Idempotent per region: once `collection_states[region.id]` exists the fan-out
/// already happened, and a second edge firing again must not double the laps.
/// A Retry upstream removes that state, so the new list is played whole
/// ([`crate::domain::loop_region::replayed_collections`]).
pub(super) fn handle_collection_entry(
    laps: Laps<'_>,
    region: &LoopRegion,
    completed: Option<(&str, &Fields)>,
    settled: &[&str],
) -> Vec<SchedulerAction> {
    let entry = collection_entry(laps.pipeline, region);
    if laps
        .run_state
        .collection_states
        .contains_key(region.id.as_str())
        || laps.run_state.is_pruned(&entry)
    {
        return Vec::new();
    }
    let completed_id = completed.map(|(id, _)| id);
    let is_ready = feeders(laps, region, &entry)
        .into_iter()
        .all(|src| feeder_resolved(laps, src, &entry, completed_id, settled));
    if !is_ready {
        return Vec::new();
    }

    let fanout = collection_fanout(
        laps.pipeline,
        region,
        the_list(laps, region, &entry, completed),
    );
    if fanout.total == 0 {
        let region_id = region.id.clone();
        let mut actions = vec![
            SchedulerAction::CollectionEmpty {
                region_id: region_id.clone(),
            },
            SchedulerAction::CollectionDone { region_id },
        ];
        actions.extend(collection_barrier_spawns(
            laps.pipeline,
            laps.run_state,
            region,
            laps.frontmatter_by_node,
            laps.vars,
            settled,
        ));
        return actions;
    }

    let mut actions = vec![SchedulerAction::CollectionStarted {
        region_id: region.id.clone(),
        entry: entry.clone(),
        members: region.members.clone(),
        total_items: fanout.total,
        items: fanout.items,
    }];
    actions.extend((1..=fanout.total).map(|iter| SchedulerAction::Spawn {
        node_id: entry.clone(),
        iter,
    }));
    actions
}

/// The collections nothing holds any more though no edge fires into them now:
/// the last producer they waited for took another branch. Call it after a
/// completion, on the Run as its routing left it.
pub fn released_collections(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, Fields>,
    vars: &Fields,
) -> Vec<SchedulerAction> {
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    let mut held = pipeline
        .loops
        .iter()
        .filter(|r| {
            r.kind == LoopKind::Collection
                && !run_state.nodes.contains_key(&collection_entry(pipeline, r))
                && is_fed(laps, r)
        })
        .peekable();
    if held.peek().is_none() {
        return Vec::new();
    }
    // A required input that died skips the entry, whatever else fired.
    let dead = unreachable_nodes(pipeline, run_state, frontmatter_by_node, vars);
    held.filter(|r| {
        let entry = collection_entry(pipeline, r);
        !dead.iter().any(|(id, _)| *id == entry)
    })
    .flat_map(|r| handle_collection_entry(laps, r, None, &[]))
    .collect()
}

/// Does the barrier of `settled` fan `region` out: does `region` wait for it, its
/// list coming from elsewhere? Of two collections in a cycle, at most one waits
/// for the other: two empty lists do not call each other for ever.
pub(super) fn fans_out_after(laps: Laps<'_>, region: &LoopRegion, settled: &LoopRegion) -> bool {
    let entry = collection_entry(laps.pipeline, region);
    feeders(laps, region, &entry)
        .iter()
        .any(|src| settled.members.iter().any(|m| m == src))
        && is_fed(laps, region)
}

/// Did a producer that is no collection itself fire into the entry of `region`?
/// The items of another collection carry no list: alone, they fan nothing out.
pub(super) fn is_fed(laps: Laps<'_>, region: &LoopRegion) -> bool {
    let entry = collection_entry(laps.pipeline, region);
    feeders(laps, region, &entry)
        .into_iter()
        .any(|src| fired_into(laps, src, &entry))
}

/// The producers the entry of `region` waits for. Not `Start`, which never runs,
/// nor a node that comes after the entry: neither can precede its first run.
fn feeders<'a>(laps: Laps<'a>, region: &LoopRegion, entry: &str) -> Vec<&'a str> {
    let pipeline = laps.pipeline;
    let is_start = |id: &str| {
        let mut nodes = pipeline.nodes.iter();
        nodes.any(|n| n.id == id && n.node_type == NodeType::Start)
    };
    let after = graph_resolver::downstream_subgraph_excluding(
        pipeline,
        entry,
        &crate::domain::loop_region::bounded_reentry_edges(pipeline),
    );
    let mut feeders: Vec<&str> = pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == entry)
        .filter(|e| crate::domain::on_demand::edge_counts(pipeline, laps.run_state, e))
        .map(|e| e.source.node.as_str())
        .filter(|src| !region.members.iter().any(|m| m == src))
        .filter(|src| !is_start(src) && !after.contains(*src))
        .collect();
    let mut seen = HashSet::new();
    feeders.retain(|src| seen.insert(*src));
    feeders
}

/// Has `src` ended, outside any collection, by an edge into `entry`? A legacy
/// `switch` fires the port it chose, which [`edges_fired_by`] does not read.
fn fired_into(laps: Laps<'_>, src: &str, entry: &str) -> bool {
    if let Some(switch) = laps.run_state.switch_states.get(src) {
        let mut edges = laps.pipeline.edges.iter();
        return edges.any(|e| {
            e.source.node == src
                && e.target.node == entry
                && e.source.carries(&switch.chosen_branch)
        });
    }
    laps.has_ended(src)
        && collection_region_for_member(laps.pipeline, src).is_none()
        && edges_fired_by(
            laps.pipeline,
            laps.run_state,
            src,
            laps.frontmatter_by_node,
            laps.vars,
        )
        .iter()
        .any(|e| e.target.node == entry)
}

/// The frontmatter `region` reads its list from: of the producers that fired
/// into its entry, the one whose `over` field is a list. When several are, the
/// first in the order of the pipeline's edges, whichever ended first. When none
/// is, the list is empty.
fn the_list<'a>(
    laps: Laps<'a>,
    region: &LoopRegion,
    entry: &str,
    completed: Option<(&str, &'a Fields)>,
) -> &'a Fields {
    static NONE: std::sync::LazyLock<Fields> = std::sync::LazyLock::new(Fields::new);
    let own = |src: &str| match completed {
        Some((id, fields)) if id == src => Some(fields),
        _ if fired_into(laps, src, entry) => laps.frontmatter_by_node.get(src),
        _ => None,
    };
    let has_the_list = |fields: &&Fields| {
        let over = region.over.as_ref().and_then(|over| fields.get(over));
        over.is_some_and(serde_yaml::Value::is_sequence)
    };
    feeders(laps, region, entry)
        .into_iter()
        .filter_map(own)
        .find(has_the_list)
        .or(completed.map(|(_, fields)| fields))
        .unwrap_or(&NONE)
}
