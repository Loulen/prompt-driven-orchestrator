//! The entry of a `kind: collection` region (ADR-0011): the fan-out of its list,
//! once every edge that feeds it is resolved.

use super::*;
use crate::domain::loop_region::{
    collection_entry, collection_fanout, collection_region_entered_by_edge,
    collection_region_for_member,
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
/// barrier targets, so a vacuous region never stalls the Run. Not while a route
/// forced here is still to come: its source may bring the list. A required input
/// that can no longer arrive starts nothing: the entry is skipped (CORE-750).
///
/// A route forced here comes through this entry too: it stands in for the
/// condition of an edge, not for the wait. When it must wait, the producer that
/// ends last fans the collection out: by its edge, by the barrier of its own
/// collection or, if its edge died, through [`owed_by_forced_routes`].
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
    let completed_id = completed.map(|(id, _)| id);
    if is_decided(laps, region, &entry)
        || !is_ready(laps, region, &entry, completed_id, settled)
        || closed_required_input(laps, &entry).is_some()
    {
        return Vec::new();
    }
    let list = the_list(laps, region, &entry, completed);
    if list.is_none() && a_forced_route_is_to_come(laps, &entry) {
        return Vec::new();
    }
    fan_out(laps, region, entry, list, settled)
}

/// The collection a route from `source`, a node or a loop, starts by its entry
/// `target`.
pub(super) fn collection_started_at<'a>(
    pipeline: &'a PipelineDef,
    source: &str,
    target: &str,
) -> Option<&'a LoopRegion> {
    collection_region_entered_by_edge(pipeline, source, target)
        .filter(|region| collection_entry(pipeline, region) == target)
}

/// Does `action` open a collection's fan-out, or its empty list?
pub fn fans_out(action: &SchedulerAction) -> bool {
    matches!(
        action,
        SchedulerAction::CollectionStarted { .. } | SchedulerAction::CollectionEmpty { .. }
    )
}

/// Add `routed` to `actions`. Two ways out of one node may lead to the same
/// collection, which starts its items once.
pub(super) fn extend_with_one_fan_out(
    actions: &mut Vec<SchedulerAction>,
    mut routed: Vec<SchedulerAction>,
) {
    if routed.iter().any(fans_out) {
        routed.retain(|action| !actions.contains(action));
    }
    actions.extend(routed);
}

/// Did the collection already fan out, or was its branch skipped?
pub(super) fn is_decided(laps: Laps<'_>, region: &LoopRegion, entry: &str) -> bool {
    let fanned_out = &laps.run_state.collection_states;
    fanned_out.contains_key(region.id.as_str()) || laps.run_state.is_pruned(entry)
}

/// Is every producer the entry waits for resolved?
fn is_ready(
    laps: Laps<'_>,
    region: &LoopRegion,
    entry: &str,
    completed: Option<&str>,
    settled: &[&str],
) -> bool {
    collection_held_by(laps, region, entry, completed, settled).is_empty()
}

/// The producers the entry of `region` still waits for.
pub(super) fn collection_held_by<'a>(
    laps: Laps<'a>,
    region: &LoopRegion,
    entry: &str,
    completed: Option<&str>,
    settled: &[&str],
) -> Vec<&'a str> {
    let mut held = feeders(laps, region, entry);
    held.retain(|src| !feeder_resolved(laps, src, entry, completed, settled));
    held
}

/// Start `entry` once per item of `list`, no list being an empty one.
fn fan_out(
    laps: Laps<'_>,
    region: &LoopRegion,
    entry: String,
    list: Option<&Fields>,
    settled: &[&str],
) -> Vec<SchedulerAction> {
    let none = Fields::new();
    let fanout = collection_fanout(laps.pipeline, region, list.unwrap_or(&none));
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
        !dead.iter().any(|skip| skip.node_id == entry)
    })
    .flat_map(|r| handle_collection_entry(laps, r, None, &[]))
    .collect()
}

/// Does the barrier of `settled` fan `region` out: does `region` wait for it, its
/// list coming from elsewhere, by an edge or by a forced route? Of two
/// collections in a cycle, at most one waits for the other: two empty lists do
/// not call each other for ever.
pub(super) fn fans_out_after(laps: Laps<'_>, region: &LoopRegion, settled: &LoopRegion) -> bool {
    let entry = collection_entry(laps.pipeline, region);
    feeders(laps, region, &entry)
        .iter()
        .any(|src| settled.members.iter().any(|m| m == src))
        && (is_fed(laps, region)
            || a_forced_route_leads_to(
                laps.pipeline,
                laps.run_state,
                &entry,
                laps.frontmatter_by_node,
                laps.vars,
            ))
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
        .filter(|src| !is_start(pipeline, src) && !after.contains(*src))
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
/// into its entry, or took a route forced to it, `completed` being one, the one
/// whose `over` field is a list. When several are, the first in the order of the
/// pipeline's edges, whichever ended first, so that every node routed in a pass
/// names the same one. A forced route replaces the edge that carries the list:
/// when one leads here, any producer that ended may give it.
fn the_list<'a>(
    laps: Laps<'a>,
    region: &LoopRegion,
    entry: &str,
    completed: Option<(&str, &'a Fields)>,
) -> Option<&'a Fields> {
    let own = |src: &str| match completed {
        Some((id, fields)) if id == src => Some(fields),
        _ => laps.frontmatter_by_node.get(src),
    };
    let has_the_list = |fields: &&Fields| {
        let over = region.over.as_ref().and_then(|over| fields.get(over));
        over.is_some_and(serde_yaml::Value::is_sequence)
    };
    let completed_id = completed.map(|(id, _)| id);
    let feeders = feeders(laps, region, entry);
    let forced = forced_producers(laps, entry);
    let is_forced = |src: &str| forced.iter().any(|id| id == src);
    let fired = feeders
        .iter()
        .copied()
        .filter(|src| completed_id == Some(*src) || is_forced(src) || fired_into(laps, src, entry));
    // A route may be forced from a node that has no edge here.
    let without_an_edge = forced.iter().map(String::as_str).chain(completed_id);
    let ended = feeders
        .iter()
        .copied()
        .filter(|src| !forced.is_empty() && laps.has_ended(src));
    fired
        .chain(without_an_edge)
        .chain(ended)
        .filter_map(own)
        .find(has_the_list)
}
