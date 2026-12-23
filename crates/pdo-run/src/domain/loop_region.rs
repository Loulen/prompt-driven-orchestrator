//! Bounded loop region engine (ADR-0011 / #148).
//!
//! A bounded loop region replaces the old `Loop` node. The region is a *named*
//! entry of the pipeline `loops:` block (`id` + `kind: bounded` + `members` +
//! `max_iter`); its iteration counter is **region-wide, keyed by `id`**.
//!
//! This module is the pure decision core: given a region, its current runtime
//! counter, and which re-entry (back) edges fired in the just-completed lap, it
//! decides whether to start the next lap — spawning the region entry **once**,
//! even when several back-edges fire (coalesced; fixes the iter+1 double-spawn,
//! #108) — or to enter the explicit `Exhausted` state at `max_iter`. It never
//! produces a silent stall.

use crate::domain::graph_resolver;
use pdo_pipeline::domain::pipeline::{LoopKind, LoopRegion, PipelineDef};

// A loop region as a document (its id, its bound, the region a cycle is born
// with) belongs to the pipeline context; how a Run laps through it is here.
pub use pdo_pipeline::domain::loops::resolve_region_max_iter;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionRuntime {
    pub current_iter: i64,
    pub max_iter: i64,
    pub exhausted: bool,
}

impl RegionRuntime {
    pub fn new(max_iter: i64) -> Self {
        Self {
            current_iter: 1,
            max_iter,
            exhausted: false,
        }
    }
}

/// The outcome of resolving a completed lap's re-entry signal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LapDecision {
    /// Start the next lap: bump the counter to `iter` and re-spawn `entry` once.
    NextLap { iter: i64, entry: String },
    /// `max_iter` reached with re-entry still requested: the region is exhausted.
    /// The caller routes an `iter >= max` exit edge if one matches, else blocks
    /// the region "exhausted — unrouted" (never a silent stall).
    Exhausted,
    /// No re-entry edge fired: the region does not loop again this turn.
    NoReentry,
}

/// Resolves one lap of a bounded region. `reentry_fired` is the number of
/// back-edges that fired in the completed lap; any positive count is
/// **coalesced** into a single next-lap entry-spawn — firing two back-edges in
/// one lap must not advance the counter twice nor spawn the entry twice.
pub fn resolve_lap(
    pipeline: &PipelineDef,
    region: &LoopRegion,
    runtime: &RegionRuntime,
    reentry_fired: usize,
) -> LapDecision {
    if reentry_fired == 0 {
        return LapDecision::NoReentry;
    }
    if runtime.current_iter >= runtime.max_iter {
        return LapDecision::Exhausted;
    }
    let entry = match graph_resolver::region_entry(pipeline, &region.members) {
        Some(e) => e,
        // A closed island with no external entry: fall back to the first member
        // so the lap still advances deterministically rather than stalling.
        None => region.members.first().cloned().unwrap_or_default(),
    };
    LapDecision::NextLap {
        iter: runtime.current_iter + 1,
        entry,
    }
}

/// The indices of a region's *re-entry* edges: member → region entry. These are
/// the back-edges whose firing requests another lap. No edge is flagged a
/// "back-edge" in the YAML — the role is derived from the region topology.
pub fn reentry_edge_indices(pipeline: &PipelineDef, region: &LoopRegion) -> Vec<usize> {
    let entry = match graph_resolver::region_entry(pipeline, &region.members) {
        Some(e) => e,
        None => match region.members.first() {
            Some(m) => m.clone(),
            None => return Vec::new(),
        },
    };
    let member_set: std::collections::HashSet<&str> =
        region.members.iter().map(String::as_str).collect();
    pipeline
        .edges
        .iter()
        .enumerate()
        .filter(|(_, e)| member_set.contains(e.source.node.as_str()) && e.target.node == entry)
        .map(|(i, _)| i)
        .collect()
}

/// [`reentry_edge_indices`] aggregated across every bounded region.
///
/// The retry-invalidation walk excludes these so it never steps backward into an
/// earlier member of the *same* lap: from a member, the back-edge leads to the
/// region entry and, through it, to every earlier member of the running lap —
/// already-validated work that must survive a retry (only the forward slice,
/// in-lap and beyond the exit, is genuinely downstream). Following the back-edge
/// is a no-op for a retry that starts at or above the entry (the entry is reached
/// forward regardless), so this exclusion is always safe to apply.
pub fn bounded_reentry_edges(pipeline: &PipelineDef) -> std::collections::HashSet<usize> {
    pipeline
        .loops
        .iter()
        .filter(|r| r.kind == LoopKind::Bounded)
        .flat_map(|r| reentry_edge_indices(pipeline, r))
        .collect()
}

/// The per-iteration edge-resolution key. Inside a region the convergence
/// resolution state must be keyed by `(loop id, iter, edge)`, so an edge that
/// fired at lap 1 is not counted resolved at lap 2.
pub fn resolution_key(loop_id: &str, iter: i64, edge_index: usize) -> String {
    format!("{loop_id}#{iter}#{edge_index}")
}

/// The bounded region `node_id` is a member of. Membership means the node's
/// iteration is governed by the region engine — `bump_region` is the right lever
/// for it, never `extend_cycle`. The entry node is a member like any other.
pub fn bounded_region_for_member<'a>(
    pipeline: &'a PipelineDef,
    node_id: &str,
) -> Option<&'a LoopRegion> {
    pipeline
        .loops
        .iter()
        .find(|r| r.kind == LoopKind::Bounded && r.members.iter().any(|m| m == node_id))
}

/// Can the bounded `region` still start a lap, read off the projection alone
/// (ADR-0082)? Its exit is undecided while it is not closed (`end_region`) and
/// either a member is still at work — running, throttled, waiting for its user
/// or interrupted, a human may resume it — or the region already started a lap
/// its entry has not reached yet. Only the entry: a member that runs on some
/// laps only (a fixer on FAIL) stays a lap behind for good once the loop exits.
///
/// What keeps a convergence fed by a guarded edge out of the loop from reading
/// that edge as resolved on the FAIL of an intermediate lap: the edge did not
/// fire, but a later lap can fire it. The readiness sweep holds no frontmatter,
/// so this structural read is all it has; the scheduler adds the just-completed
/// lap's own back-edge on top of it.
pub fn bounded_region_in_flight(
    pipeline: &PipelineDef,
    region: &LoopRegion,
    run_state: &crate::domain::state::RunState,
) -> bool {
    use crate::domain::state::NodeStatus;
    let loop_state = run_state.loop_states.get(region.id.as_str());
    if loop_state.is_some_and(|ls| ls.done) {
        return false;
    }
    let entry = graph_resolver::region_entry(pipeline, &region.members)
        .or_else(|| region.members.first().cloned());
    let current_iter = loop_state.map(|ls| ls.current_iter);
    region.members.iter().any(|member| {
        run_state.nodes.get(member.as_str()).is_some_and(|n| {
            let at_work = !n.status.is_settled_complete()
                && !matches!(
                    n.status,
                    NodeStatus::Failed | NodeStatus::Stopped | NodeStatus::Stale
                );
            let lap_not_reached = entry.as_deref() == Some(member.as_str())
                && current_iter.is_some_and(|lap| n.iter < lap);
            at_work || lap_not_reached
        })
    })
}

/// The bounded region a `node_id` is an entry of, *and* the given edge re-enters
/// (ADR-0011 / #148). Used by the scheduler to recognise that a fired edge into
/// `target` is a region re-entry (back-edge) rather than a plain forward edge, so
/// region iteration / exhaustion governs the spawn instead of the generic path.
/// Returns the first matching `bounded` region whose entry is `target` and whose
/// members include `source` (the back-edge `source -> target` closes the region).
pub fn bounded_region_reentered_by_edge<'a>(
    pipeline: &'a PipelineDef,
    source: &str,
    target: &str,
) -> Option<&'a LoopRegion> {
    pipeline.loops.iter().find(|region| {
        region.kind == LoopKind::Bounded
            && region.members.iter().any(|m| m == source)
            && reentry_edge_indices(pipeline, region).iter().any(|&i| {
                let e = &pipeline.edges[i];
                e.source.node == source && e.target.node == target
            })
    })
}

/// The bounded region a fired `source -> target` edge ENTERS from outside:
/// `target` is a member, `source` is not. Distinct from
/// [`bounded_region_reentered_by_edge`] (a member→entry back-edge). The scheduler
/// uses this to give a bounded region a `loop_states` entry from lap 1; without
/// it, a region gained one only on its first *re-entry*, leaving "region on lap
/// 1" indistinguishable from "no loop at all" (ADR-0025 §4).
pub fn bounded_region_entered_by_edge<'a>(
    pipeline: &'a PipelineDef,
    source: &str,
    target: &str,
) -> Option<&'a LoopRegion> {
    pipeline.loops.iter().find(|r| {
        r.kind == LoopKind::Bounded
            && r.members.iter().any(|m| m == target)
            && !r.members.iter().any(|m| m == source)
    })
}

/// The outcome of an exhausted bounded region (ADR-0011 / #148).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExhaustionOutcome {
    /// An `iter >= max` (or otherwise matching) exit edge routes the exhaustion
    /// to one or more external targets. Targets are de-duplicated, in edge order.
    Routed(Vec<String>),
    /// No exit edge matched: the region is blocked "exhausted — unrouted"
    /// (routable by the Pipeline Manager), never a silent stall.
    Unrouted,
}

/// Decides what happens when a bounded region reaches `max_iter` with re-entry
/// still requested. Evaluates each member's outgoing edges at `iter = max_iter`
/// (reusing the conditional-edge router, so an `iter >= max` guard fires) and
/// collects the edges leaving the region (member → non-member). If any fire, the
/// exhaustion is `Routed` to their external targets; otherwise it is `Unrouted`.
pub fn exhaustion_outcome(
    pipeline: &PipelineDef,
    region: &LoopRegion,
    runtime: &RegionRuntime,
    frontmatter: &std::collections::HashMap<String, serde_yaml::Value>,
    vars: &std::collections::HashMap<String, serde_yaml::Value>,
) -> ExhaustionOutcome {
    let member_set: std::collections::HashSet<&str> =
        region.members.iter().map(String::as_str).collect();

    let mut targets: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    for member in &region.members {
        let outgoing: Vec<&pdo_pipeline::domain::pipeline::EdgeDef> = pipeline
            .edges
            .iter()
            .filter(|e| e.source.node == *member)
            .collect();
        let fired = crate::domain::edge_router::fired_edges(
            &outgoing,
            frontmatter,
            vars,
            runtime.current_iter,
        );
        for e in fired {
            if !member_set.contains(e.target.node.as_str()) && seen.insert(e.target.node.clone()) {
                targets.push(e.target.node.clone());
            }
        }
    }

    if targets.is_empty() {
        ExhaustionOutcome::Unrouted
    } else {
        ExhaustionOutcome::Routed(targets)
    }
}

// Collection region engine (ADR-0011). A `collection` region (ex-ForEach)
// carries an `over: <field>` driver naming a list in the entering artifact's
// frontmatter. It fans the region entry out **in parallel**, one lap per item;
// the region's outgoing edges fire **once, on the barrier** — when every item
// finishes — so the downstream node converges on every lap (ADR-0082). An empty
// collection fires the barrier immediately with zero item-artifacts.

/// Resolves a collection region's driver list from the entering artifact's
/// frontmatter. The list is the value of the region's `over` field; a missing or
/// non-list field resolves to the empty collection (sharp tool, ADR-0001 — no
/// error; an empty collection simply fires the barrier immediately).
pub fn resolve_collection(
    region: &LoopRegion,
    frontmatter: &std::collections::HashMap<String, serde_yaml::Value>,
) -> Vec<serde_yaml::Value> {
    let over = match region.over.as_deref() {
        Some(o) => o,
        None => return Vec::new(),
    };
    frontmatter
        .get(over)
        .and_then(|v| v.as_sequence())
        .cloned()
        .unwrap_or_default()
}

/// The fan-out plan for a collection region. An empty collection has
/// `total == 0` and no entry spawns — the caller fires the barrier immediately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionFanout {
    pub total: i64,
    pub entry: String,
    pub items: Vec<serde_yaml::Value>,
}

/// Plans the parallel fan-out. The region entry — the member fed from outside;
/// for a single-member collection, the lone member — is the node spawned **once
/// per item**, at laps `1..=total`.
pub fn collection_fanout(
    pipeline: &PipelineDef,
    region: &LoopRegion,
    frontmatter: &std::collections::HashMap<String, serde_yaml::Value>,
) -> CollectionFanout {
    let items = resolve_collection(region, frontmatter);
    let total = items.len() as i64;
    let entry = match graph_resolver::region_entry(pipeline, &region.members) {
        Some(e) => e,
        None => region.members.first().cloned().unwrap_or_default(),
    };
    CollectionFanout {
        total,
        entry,
        items,
    }
}

/// The **barrier**: every item-lap of a collection region has completed.
/// `completed_iters` is the set of laps whose every member has finished. An
/// empty collection is barriered vacuously, so the caller fires immediately.
pub fn collection_barrier_reached(
    total: i64,
    completed_iters: &std::collections::HashSet<i64>,
) -> bool {
    if total == 0 {
        return true;
    }
    (1..=total).all(|i| completed_iters.contains(&i))
}

/// The collection region `node_id` is a member of. Membership means the node is
/// spawned once per item by the region engine, never by the generic forward
/// path, and its member→non-member edges fire only on the barrier.
pub fn collection_region_for_member<'a>(
    pipeline: &'a PipelineDef,
    node_id: &str,
) -> Option<&'a LoopRegion> {
    pipeline
        .loops
        .iter()
        .find(|r| r.kind == LoopKind::Collection && r.members.iter().any(|m| m == node_id))
}

/// The collection region a fired `source -> target` edge ENTERS: `target` is a
/// member, `source` is not. Such an edge carries the artifact whose frontmatter
/// holds the region's `over` list — the scheduler hands it to the fan-out engine
/// instead of the generic forward-spawn path.
pub fn collection_region_entered_by_edge<'a>(
    pipeline: &'a PipelineDef,
    source: &str,
    target: &str,
) -> Option<&'a LoopRegion> {
    pipeline.loops.iter().find(|r| {
        r.kind == LoopKind::Collection
            && r.members.iter().any(|m| m == target)
            && !r.members.iter().any(|m| m == source)
    })
}

/// The external targets a collection region's barrier fires into. Fired
/// **once**, in edge order, de-duplicated — the downstream node converges
/// on every lap (ADR-0082). Collection-region outgoing edges are unconditional
/// (the lap count is the collection, not a guard), so every one fires.
pub fn collection_barrier_targets(pipeline: &PipelineDef, region: &LoopRegion) -> Vec<String> {
    let member_set: std::collections::HashSet<&str> =
        region.members.iter().map(String::as_str).collect();
    let mut targets: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for edge in &pipeline.edges {
        if member_set.contains(edge.source.node.as_str())
            && !member_set.contains(edge.target.node.as_str())
            && seen.insert(edge.target.node.clone())
        {
            targets.push(edge.target.node.clone());
        }
    }
    targets
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::graph_text;

    /// What waits for a whole collection: each node its members feed, once, in the order of the edges.
    #[test]
    fn what_follows_a_collection() {
        let graph = r#"
start -> list
list -> work
work -> log
work -> join
work.notes -> join.notes
list -> join
join -> end
log -> end
loop {"id": "fan", "kind": "collection", "members": ["work"], "over": "items"}
"#;
        let graph = graph_text::pipeline(graph).to_string();
        let pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(&graph)
            .unwrap()
            .pipeline;
        let targets = collection_barrier_targets(&pipeline, &pipeline.loops[0]);
        assert_eq!(targets, ["log", "join"]);
    }
}
