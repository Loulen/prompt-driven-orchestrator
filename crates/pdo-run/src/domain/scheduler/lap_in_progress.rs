//! What the lap in progress of a bounded loop still owes: which members can
//! still run in it, so that a node waits for its feeders at every lap (the
//! natural fan-in of a join, `CONTEXT.md` › Loops), not at the first one only.
//!
//! A feeder holds a node while it is **still to come** in the lap: at work, or
//! able to start. Nothing else does: a branch not taken at this lap, a member
//! that runs at some laps only, a loop never entered. Hence two duties once a
//! node is held: start it when the last of its feeders dies instead of ending
//! ([`super::lap_release`]), and let a member still at work when the loop moved on
//! run the lap in progress, or the join would wait for a lap nobody runs.

use super::*;
use crate::domain::loop_region::{bounded_region_for_member, bounded_region_reentered_by_edge};
use crate::domain::on_demand::edge_counts;
use pdo_pipeline::domain::pipeline::{EdgeDef, LoopKind, LoopRegion};

/// Every producer's frontmatter, by node.
type Fields = HashMap<String, HashMap<String, serde_yaml::Value>>;

/// What the routing reads of a Run.
#[derive(Clone, Copy)]
pub(super) struct Laps<'a> {
    pub pipeline: &'a PipelineDef,
    pub run_state: &'a RunState,
    pub frontmatter_by_node: &'a Fields,
    pub vars: &'a HashMap<String, serde_yaml::Value>,
}

impl<'a> Laps<'a> {
    pub fn new(
        pipeline: &'a PipelineDef,
        run_state: &'a RunState,
        frontmatter_by_node: &'a Fields,
        vars: &'a HashMap<String, serde_yaml::Value>,
    ) -> Self {
        Self {
            pipeline,
            run_state,
            frontmatter_by_node,
            vars,
        }
    }

    /// Does `source`, a member of a bounded loop, still owe `target` its output
    /// of the lap? `Some(false)`: resolved. `None`: no lap decides this edge,
    /// the other checks do. The lap is the one `just_completed` ran, or else
    /// the one in progress.
    pub fn owes_this_lap(
        &self,
        source: &str,
        target: &str,
        just_completed: Option<&str>,
    ) -> Option<bool> {
        let Some(region) = shared_region(self.pipeline, source, target) else {
            return self.owes_after_the_loop(source, target);
        };
        if self.leads_back_to(region, source, target) {
            return Some(false);
        }
        let lap = just_completed
            .filter(|id| is_member(region, id))
            .and_then(|id| self.iter(id))
            .unwrap_or_else(|| lap_in_progress(self.pipeline, self.run_state, region));
        // Not through `target` itself: it would wait for its own output.
        let to_come = || self.still_to_come(region, lap, Some(target));
        Some(!self.settled_at(source, lap) && to_come().contains(source))
    }

    /// The same for a `target` outside the loop: it waits for a `source` that
    /// ran an earlier lap and is still to come in the one in progress. Only at
    /// its first run: a node an outer cycle runs again counts no lap.
    fn owes_after_the_loop(&self, source: &str, target: &str) -> Option<bool> {
        let region = bounded_region_for_member(self.pipeline, source)?;
        let lap = lap_in_progress(self.pipeline, self.run_state, region);
        (!self.run_state.nodes.contains_key(target)
            && self.iter(source).is_some_and(|iter| iter < lap)
            && self.still_to_come(region, lap, None).contains(source))
        .then_some(true)
    }

    /// Does `source` fire, from a lap already over, into a node of its loop that
    /// another member feeds too and that can still run the lap in progress? That
    /// join runs this lap, not the old one. When this lap no longer leads to it,
    /// it runs the one its feeders ran.
    pub fn late_into_a_join(&self, source: &str, target: &str) -> bool {
        let Some(region) = shared_region(self.pipeline, source, target) else {
            return false;
        };
        let lap = lap_in_progress(self.pipeline, self.run_state, region);
        self.iter(source).is_some_and(|iter| iter < lap)
            && self.pipeline.edges.iter().any(|e| {
                e.target.node == target
                    && e.source.node != source
                    && e.source.node != target
                    && is_member(region, &e.source.node)
                    && edge_counts(self.pipeline, self.run_state, e)
            })
            && self.still_to_come(region, lap, None).contains(target)
    }

    /// Has an edge of the lap in progress fired into a member that has not run this
    /// lap and can? The loop then goes on, though nobody may be at work yet.
    pub fn a_member_is_due(&self, region: &LoopRegion) -> bool {
        let lap = lap_in_progress(self.pipeline, self.run_state, region);
        !self.due(region, lap).is_empty()
    }

    /// Did a member that ran the lap in progress ask for the next one, which
    /// `max_iter` allows? The back-edge of a member that stayed on an earlier lap
    /// asked for a lap already taken, and a route forced from a member replaced its
    /// own.
    pub fn goes_round_again(&self, region: &LoopRegion, max_iter: i64) -> bool {
        let lap = lap_in_progress(self.pipeline, self.run_state, region);
        let entry = entry(self.pipeline, region);
        lap < max_iter
            && self.pipeline.edges.iter().any(|e| {
                is_member(region, &e.source.node)
                    && !self.run_state.forced_routes.contains_key(&e.source.node)
                    && Some(e.target.node.as_str()) == entry
                    && self.settled_at(&e.source.node, lap)
                    && self.fired(e)
            })
    }

    /// The members of `region` at work, or that can still start, in `lap`: the
    /// ones at work, the ones a fired edge of the lap or a live edge from
    /// outside leads to, and everything after them, but for what comes only
    /// after `without`.
    pub(super) fn still_to_come(
        &self,
        region: &'a LoopRegion,
        lap: i64,
        without: Option<&str>,
    ) -> HashSet<&'a str> {
        let mut to_come = self.due(region, lap);
        to_come.extend(region.members.iter().map(String::as_str).filter(|id| {
            match self.run_state.nodes.get(*id) {
                Some(node) => !node.status.is_settled_complete(),
                None => self.fed_from_outside(region, id),
            }
        }));
        let after = without.map(|id| self.waiting_for(region, lap, id));
        let after = after.unwrap_or_default();
        to_come.retain(|id| !after.contains(id));
        let mut queue: Vec<&str> = to_come.iter().copied().collect();
        while let Some(source) = queue.pop() {
            for edge in self.edges_from(source) {
                let target = edge.target.node.as_str();
                if !after.contains(target)
                    && self.can_start(region, lap, source, target)
                    && to_come.insert(target)
                {
                    queue.push(target);
                }
            }
        }
        to_come
    }

    /// `id`, and the members of `region` not at work that wait for it to run
    /// `lap`, one through the other: none of them comes before it.
    fn waiting_for(&self, region: &LoopRegion, lap: i64, id: &str) -> HashSet<&'a str> {
        let member = self.pipeline.nodes.iter().find(|n| n.id == id);
        let mut waiting: HashSet<&str> = member.map(|n| n.id.as_str()).into_iter().collect();
        let mut queue: Vec<&str> = waiting.iter().copied().collect();
        while let Some(source) = queue.pop() {
            for edge in self.edges_from(source) {
                let target = edge.target.node.as_str();
                let mut nodes = self.run_state.nodes.get(target).into_iter();
                if self.can_start(region, lap, source, target)
                    && nodes.all(|n| n.status.is_settled_complete())
                    && !self.leads_back_to(region, source, target)
                    && waiting.insert(target)
                {
                    queue.push(target);
                }
            }
        }
        waiting
    }

    /// The members the fired edges of `lap` lead to and that have not run it.
    fn due(&self, region: &LoopRegion, lap: i64) -> HashSet<&'a str> {
        self.pipeline
            .edges
            .iter()
            .filter(|e| {
                let source = e.source.node.as_str();
                is_member(region, source)
                    && self.settled_at(source, lap)
                    && self.can_start(region, lap, source, &e.target.node)
                    && self.fired(e)
            })
            .map(|e| e.target.node.as_str())
            .collect()
    }

    /// May an edge `source -> target` start `target` at `lap`? The conditions of
    /// [`forward_spawn_iter`]: a member that already ran runs again only when it
    /// leads back to `source`, never on an on-demand node's behalf. Counting one
    /// that does not would hold its targets for ever.
    pub(super) fn can_start(
        &self,
        region: &LoopRegion,
        lap: i64,
        source: &str,
        target: &str,
    ) -> bool {
        let on_demand = |id: &str| {
            self.pipeline
                .nodes
                .iter()
                .any(|n| n.id == id && n.on_demand)
        };
        // A `loop` or a `switch` never runs, so it never settles either.
        let runs =
            self.pipeline.nodes.iter().any(|n| {
                n.id == target && !matches!(n.node_type, NodeType::Loop | NodeType::Switch)
            });
        is_member(region, target)
            && runs
            && entry(self.pipeline, region) != Some(target)
            && !on_demand(target)
            && lap <= last_lap_to_run(self.pipeline, self.run_state, region, self.vars)
            && self.iter(target).is_none_or(|iter| {
                // Skipped at each lap so far: as one that never ran.
                iter < lap
                    && (self.run_state.delivers_nothing(target)
                        || (!on_demand(source)
                            && graph_resolver::reaches(self.pipeline, target, source)))
            })
    }

    /// Can an edge from outside `region` still start `id`, which never ran?
    fn fed_from_outside(&self, region: &LoopRegion, id: &str) -> bool {
        self.pipeline.edges.iter().any(|e| {
            e.target.node == id
                && !is_member(region, &e.source.node)
                && edge_counts(self.pipeline, self.run_state, e)
                && !edge_is_dead(
                    self.pipeline,
                    self.run_state,
                    e,
                    self.frontmatter_by_node,
                    self.vars,
                    &mut HashSet::new(),
                )
        })
    }

    /// Is `source -> target` an edge back inside a lap of `region`, no
    /// precondition of its target? A conditional one is as soon as `target` leads
    /// to `source` without going through the entry; an unconditional one, only
    /// when nothing decides on the way, or neither would ever start.
    pub(super) fn leads_back_to(&self, region: &LoopRegion, source: &str, target: &str) -> bool {
        let entry = entry(self.pipeline, region);
        let guarded = EdgeDef::is_guarded;
        let edges = &self.pipeline.edges;
        let conditional = edges
            .iter()
            .filter(|e| e.source.node == source && e.target.node == target)
            .all(guarded);
        let excluded: HashSet<usize> = (0..edges.len())
            .filter(|i| {
                let e = &edges[*i];
                Some(e.target.node.as_str()) == entry || (!conditional && guarded(e))
            })
            .collect();
        graph_resolver::downstream_subgraph_excluding(self.pipeline, target, &excluded)
            .contains(source)
    }

    fn iter(&self, id: &str) -> Option<i64> {
        self.run_state.nodes.get(id).map(|n| n.iter)
    }

    /// Has `id` run `lap`, or a later one, to its end? A pruned node has not.
    pub(super) fn settled_at(&self, id: &str, lap: i64) -> bool {
        self.has_ended(id) && self.iter(id).is_some_and(|iter| iter >= lap)
    }

    pub(super) fn has_ended(&self, id: &str) -> bool {
        self.run_state
            .nodes
            .get(id)
            .is_some_and(|n| n.status.is_settled_complete() && !n.pruned)
    }

    pub(super) fn edges_from(&self, id: &str) -> Vec<&'a EdgeDef> {
        let edges = self.pipeline.edges.iter();
        edges.filter(|e| e.source.node == id).collect()
    }

    /// Did `edge` fire when its source last ended?
    pub(super) fn fired(&self, edge: &EdgeDef) -> bool {
        let source = edge.source.node.as_str();
        match self.run_state.forced_routes.get(source) {
            Some(target) => edge.target.node == *target,
            None if edge.limit => self.follows_the_limit(edge),
            None => let_through(*self, source)
                .iter()
                .any(|e| std::ptr::eq(*e, edge)),
        }
    }
}

pub(super) fn is_member(region: &LoopRegion, id: &str) -> bool {
    region.members.iter().any(|m| m == id)
}

/// The member that starts each lap: the target of the region's back-edges.
pub(super) fn entry<'a>(pipeline: &PipelineDef, region: &'a LoopRegion) -> Option<&'a str> {
    let entry = graph_resolver::region_entry(pipeline, &region.members);
    let is_entry = |m: &&String| entry.as_ref().is_none_or(|e| e == *m);
    region.members.iter().find(is_entry).map(String::as_str)
}

/// The bounded region both ends of an edge belong to.
pub(super) fn shared_region<'a>(
    pipeline: &'a PipelineDef,
    a: &str,
    b: &str,
) -> Option<&'a LoopRegion> {
    pipeline
        .loops
        .iter()
        .find(|r| r.kind == LoopKind::Bounded && is_member(r, a) && is_member(r, b))
}

/// The lap in progress of `region`: the one its entry runs, or ran last. The
/// region's counter stands in for an entry a Retry reset, only then: it stays
/// ahead of an entry run again from lap 1 (Cancel, then Reopen).
pub(super) fn lap_in_progress(
    pipeline: &PipelineDef,
    run_state: &RunState,
    region: &LoopRegion,
) -> i64 {
    entry(pipeline, region)
        .and_then(|id| run_state.nodes.get(id).map(|n| n.iter))
        .or_else(|| {
            let counter = run_state.loop_states.get(region.id.as_str());
            counter.map(|ls| ls.current_iter)
        })
        .unwrap_or(1)
}

/// Has no member of `region` reached `lap`, at work, waiting for a slot or over?
pub(super) fn lap_never_started(run_state: &RunState, region: &LoopRegion, lap: i64) -> bool {
    let mut nodes = region.members.iter().filter_map(|m| run_state.nodes.get(m));
    nodes.all(|n| n.iter < lap)
}

/// Is a feeder of `node_id`, a node the readiness sweep found ready, still to
/// come in the lap in progress ([`Laps::owes_this_lap`])? An edge back from a
/// loop the node leads to is no precondition of its first run.
pub(super) fn held_by_the_lap(laps: Laps<'_>, node_id: &str) -> bool {
    laps.pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id && e.source.node != node_id)
        .filter(|e| edge_counts(laps.pipeline, laps.run_state, e))
        .map(|e| e.source.node.as_str())
        .filter(|src| bounded_region_reentered_by_edge(laps.pipeline, src, node_id).is_none())
        .filter(|src| {
            shared_region(laps.pipeline, src, node_id).is_some()
                || !graph_resolver::reaches(laps.pipeline, node_id, src)
        })
        .any(|src| laps.owes_this_lap(src, node_id, None) == Some(true))
}

/// The latest lap of the members that feed `node_id` inside its loop: the one a
/// member that never ran starts at. `None` for its entry, or outside a loop.
pub(super) fn lap_of_the_feeders(laps: Laps<'_>, node_id: &str) -> Option<i64> {
    let region = bounded_region_for_member(laps.pipeline, node_id)?;
    if entry(laps.pipeline, region) == Some(node_id) {
        return None;
    }
    laps.pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id && is_member(region, &e.source.node))
        .filter(|e| laps.has_ended(&e.source.node))
        .filter_map(|e| laps.iter(&e.source.node))
        .max()
}
