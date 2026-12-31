//! The « limit reached » edge of a bounded loop (`limit: true`, ADR
//! draft-suite-limite-atteinte): followed when the loop asks for one more lap and
//! the cap in force leaves none. It speaks for the loop: whichever member asked,
//! this one edge leaves, and its target reads the output of that member. A cost cap
//! that is reached, a loop closed by hand and a forced route never follow it.

use std::borrow::Cow;

use super::left_loops::asking_for_a_lap_after;
use super::*;
use crate::domain::loop_region::{
    bounded_region_for_member, bounded_region_reentered_by_edge, resolve_region_max_iter,
};
use crate::domain::state::{NodeState, NodeStatus};
use pdo_pipeline::domain::pipeline::{
    limit_edge_of, limited_loop, EdgeDef, LoopKind, LoopRegion, NodeDef,
};

impl<'a> Laps<'a> {
    /// The members that asked for one more lap of `region` when it has none left,
    /// once its last lap is over: a member still at work, or about to start, may ask
    /// too, and the target reads the output of one of those that did.
    pub(super) fn asked_past_the_limit(self, region: &LoopRegion) -> Vec<&'a str> {
        let run_state = self.run_state;
        let state = run_state.loop_states.get(region.id.as_str());
        if state.is_some_and(|ls| ls.done)
            || run_state.forced_routes.contains_key(region.id.as_str())
        {
            return Vec::new();
        }
        // A lap opened, none of its nodes launched: decided as if it were not.
        let counter = state.map_or(1, |ls| ls.current_iter);
        let is_unplayed = counter > 1 && lap_never_started(run_state, region, counter);
        let lap = if is_unplayed { counter - 1 } else { counter };
        if lap < effective_region_max_iter(run_state, region, self.vars)
            || self.is_at_work(region)
            || self.a_member_is_due(region)
        {
            return Vec::new();
        }
        asking_for_a_lap_after(self, region, lap)
            .into_iter()
            .map(|(member, _)| member.node_id.as_str())
            .collect()
    }

    /// Is the « limit reached » edge `edge` followed?
    pub(super) fn follows_the_limit(self, edge: &EdgeDef) -> bool {
        limited_loop(self.pipeline, edge)
            .is_some_and(|region| !self.asked_past_the_limit(region).is_empty())
    }

    fn is_at_work(self, region: &LoopRegion) -> bool {
        let mut nodes = region
            .members
            .iter()
            .filter_map(|m| self.run_state.nodes.get(m));
        nodes.any(|n| {
            !n.status.is_settled_complete()
                && !matches!(
                    n.status,
                    NodeStatus::Failed | NodeStatus::Stopped | NodeStatus::Stale
                )
        })
    }

    /// What starts `target`, the node the exhausted `region` leaves to, with lap 1 of
    /// the loop it opens. Nothing for a node that already runs, or that starts on
    /// demand only (ADR-0086).
    pub(super) fn start_past_the_limit(
        self,
        region: &LoopRegion,
        target: &str,
    ) -> Vec<SchedulerAction> {
        let (pipeline, run_state) = (self.pipeline, self.run_state);
        let on_demand = |n: &NodeDef| n.id == target && n.on_demand;
        if pipeline.nodes.iter().any(on_demand) {
            return Vec::new();
        }
        let mut actions = Vec::new();
        let iter = match run_state.nodes.get(target) {
            Some(node) if self.ran_before_the_limit(region, node) => node.iter + 1,
            Some(_) => return Vec::new(),
            None => {
                let into = bounded_region_for_member(pipeline, target);
                actions.extend(
                    into.filter(|r| !run_state.loop_states.contains_key(&r.id))
                        .map(|r| SchedulerAction::LoopIterStarted {
                            loop_node_id: r.id.clone(),
                            iter: 1,
                            max_iter: resolve_region_max_iter(r, self.vars),
                        }),
                );
                into.map_or(1, |r| lap_in_progress(pipeline, run_state, r))
            }
        };
        actions.push(SchedulerAction::Spawn {
            node_id: target.to_string(),
            iter,
        });
        actions
    }

    /// Did `node` end its last run before the loop asked for the lap it does not have?
    /// It leads back to the loop, which ran out of laps again: `node` runs again.
    fn ran_before_the_limit(self, region: &LoopRegion, node: &NodeState) -> bool {
        let time = |at: Option<&String>| chrono::DateTime::parse_from_rfc3339(at?).ok();
        let asked = self.asked_past_the_limit(region).into_iter();
        let asked_at = asked
            .filter_map(|m| time(self.run_state.nodes.get(m)?.completed_at.as_ref()))
            .max();
        let started_at = time(node.started_at.as_ref());
        node.status.is_settled_complete()
            && asked_at.is_some_and(|asked| started_at.is_some_and(|started| started < asked))
    }
}

/// Can the « limit reached » edge `edge` no longer be followed? Not while its loop
/// may still run out of laps: a member that has not settled, whatever stopped it, or
/// one that may start another lap. `seen`: as in [`is_node_dead`].
pub(super) fn limit_edge_is_dead(
    laps: Laps<'_>,
    edge: &EdgeDef,
    seen: &mut HashSet<String>,
) -> bool {
    let (pipeline, run_state) = (laps.pipeline, laps.run_state);
    let Some(region) = limited_loop(pipeline, edge) else {
        return true;
    };
    let closed = run_state.loop_states.get(region.id.as_str());
    if closed.is_some_and(|ls| ls.done) || run_state.forced_routes.contains_key(&region.id) {
        return true;
    }
    if !laps.asked_past_the_limit(region).is_empty() {
        return false;
    }
    let (fields, vars) = (laps.frontmatter_by_node, laps.vars);
    region.members.iter().all(|m| match run_state.nodes.get(m) {
        Some(node) => node.status.is_settled_complete() && !bounded_loop_still_iterating(laps, m),
        None => is_node_dead(pipeline, run_state, m, fields, vars, seen),
    })
}

/// Is `edge` the « limit reached » edge of a loop that asks for a lap it does not
/// have?
pub(crate) fn is_followed_past_the_limit(
    pipeline: &PipelineDef,
    run_state: &RunState,
    edge: &EdgeDef,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> bool {
    Laps::new(pipeline, run_state, frontmatter_by_node, vars).follows_the_limit(edge)
}

/// Did `source` ask for the lap after `lap`, past what the loop allows: what a
/// « limit reached » edge out of it delivered to a consumer that reads this lap.
/// `already_ran`: the consumer started before now, and the cap may have changed
/// since, or the loop been closed.
pub(crate) fn delivers_past_the_limit(
    pipeline: &PipelineDef,
    run_state: &RunState,
    edge: &EdgeDef,
    lap: i64,
    fields: &HashMap<String, serde_yaml::Value>,
    vars: &HashMap<String, serde_yaml::Value>,
    already_ran: bool,
) -> bool {
    let Some(region) = limited_loop(pipeline, edge) else {
        return false;
    };
    let in_force = effective_region_max_iter(run_state, region, vars);
    let declared = resolve_region_max_iter(region, vars);
    let closed = run_state.loop_states.get(region.id.as_str());
    let over = match already_ran {
        true => lap >= in_force.min(declared),
        false => lap >= in_force && !closed.is_some_and(|ls| ls.done),
    };
    over && back_edge_fired_by(
        pipeline,
        run_state,
        region,
        &edge.source.node,
        lap,
        fields,
        vars,
    )
    .is_some()
}

/// The back-edge of `region` that `member` fired at `lap`, on the `fields` it wrote.
pub(super) fn back_edge_fired_by<'a>(
    pipeline: &'a PipelineDef,
    run_state: &RunState,
    region: &LoopRegion,
    member: &str,
    lap: i64,
    fields: &HashMap<String, serde_yaml::Value>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Option<&'a EdgeDef> {
    let edges = pipeline.edges.iter();
    let outgoing: Vec<&EdgeDef> = edges.filter(|e| e.source.node == member).collect();
    let guard_vars = vars_under_cap(run_state, region, vars);
    let fired = edge_router::fired_edges(&outgoing, fields, &guard_vars, lap);
    fired.into_iter().find(|e| {
        // `None` for a collection: its barrier is replayed apart.
        bounded_region_reentered_by_edge(pipeline, member, &e.target.node)
            .is_some_and(|r| r.id == region.id)
    })
}

/// The loops whose « limit reached » edge leads to `node_id`: their members are what
/// [`read_past_the_limit`] needs the last lap and the frontmatter of.
pub fn limited_loops_into<'a>(pipeline: &'a PipelineDef, node_id: &str) -> Vec<&'a LoopRegion> {
    let regions = pipeline.loops.iter();
    regions
        .filter(|region| region.kind == LoopKind::Bounded)
        .filter(|region| limit_edge_of(pipeline, region).is_some_and(|e| e.target.node == node_id))
        .collect()
}

/// `pipeline` as `node_id` reads its inputs: a « limit reached » edge into it brings
/// the output that asked for one more lap, so it comes from the member that did,
/// with the ports of its edge back. The member the edge is drawn from when it asked
/// too, else the first one of the loop. `last_laps`: the lap each member had
/// completed last when `node_id` started, `fields` what it wrote then.
pub fn read_past_the_limit<'a>(
    pipeline: &'a PipelineDef,
    run_state: &RunState,
    node_id: &str,
    last_laps: &HashMap<String, i64>,
    fields: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Cow<'a, PipelineDef> {
    let empty = HashMap::new();
    let mut read = Cow::Borrowed(pipeline);
    for region in limited_loops_into(pipeline, node_id) {
        let laps = region.members.iter().filter_map(|m| last_laps.get(m));
        let last = laps.max().copied().unwrap_or(1);
        let asked = |member: &String| {
            let is_last = last_laps.get(member) == Some(&last);
            let own = fields.get(member).unwrap_or(&empty);
            (is_last && !run_state.forced_routes.contains_key(member))
                .then(|| back_edge_fired_by(pipeline, run_state, region, member, last, own, vars))
                .flatten()
        };
        for (index, edge) in pipeline.edges.iter().enumerate() {
            let is_limit = limited_loop(pipeline, edge).is_some_and(|r| r.id == region.id);
            if !is_limit || edge.target.node != node_id || asked(&edge.source.node).is_some() {
                continue;
            }
            if let Some(back) = region.members.iter().find_map(asked) {
                read.to_mut().edges[index].source = back.source.clone();
            }
        }
    }
    read
}
