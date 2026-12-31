//! A **required** input that can no longer arrive (ADR-0011): its node is
//! skipped, whatever its other inputs bring and in whichever order. In a bounded
//! loop the question is asked at each lap (CORE-750): a file of an earlier lap
//! does not count, and an input still on its way is waited for.

use super::*;
use crate::domain::loop_region::{
    bounded_region_for_member, bounded_region_reentered_by_edge, collection_region_for_member,
};
use crate::domain::on_demand::edge_counts;
use pdo_pipeline::domain::pipeline::{EdgeDef, Port};

/// How the reason of a skip for want of a required input starts.
pub(super) const REQUIRED_INPUT: &str = "required input";

/// What becomes of a required input, or of one edge feeding it. The best of its
/// edges speaks for an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Arrival {
    /// It can no longer arrive.
    Closed,
    /// Its source may still deliver.
    OnItsWay,
    Arrived,
}

/// The first required input of `node_id` that every edge feeding it leaves
/// closed, in the lap in progress for a member of a bounded loop. `None` for a
/// node a forced route leads to: it is launched whatever its edges say. An
/// emergent-input node declares no ports: only its edges as a whole kill it.
pub(super) fn closed_required_input<'a>(laps: Laps<'a>, node_id: &str) -> Option<&'a str> {
    let mut inputs = laps.required_inputs(node_id, &|_| false);
    let (closed, _) = inputs.find(|(_, arrival)| *arrival == Arrival::Closed)?;
    (!laps.is_forced(node_id)).then_some(closed.name.as_str())
}

/// Has every required input of `node_id` arrived? The routing starts it only
/// then: when its last edge fires, or never.
pub(super) fn has_its_required_inputs(laps: Laps<'_>, node_id: &str) -> bool {
    has_its_required_inputs_with(laps, node_id, &|_| false)
}

/// The same when some edges are `firing` now whatever the output of their source
/// says: the exits of an exhausted loop, decided by the member that closes the lap.
pub(super) fn has_its_required_inputs_with(
    laps: Laps<'_>,
    node_id: &str,
    firing: &dyn Fn(&EdgeDef) -> bool,
) -> bool {
    let mut inputs = laps.required_inputs(node_id, firing);
    inputs.all(|(_, arrival)| arrival == Arrival::Arrived) || laps.is_forced(node_id)
}

/// The nodes skipped for want of a required input that hold a way to `End`, each
/// with the reason that names it: at the lap in progress for a member of a bounded
/// loop, whether the skip is in the log already or about to be. Not a node the Run
/// went on without ([`Laps::leads_unplayed`]).
pub(super) fn closed_inputs(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<(String, String)> {
    let is_current = |id: &str, iter: i64| {
        bounded_region_for_member(pipeline, id)
            .is_none_or(|region| iter >= lap_in_progress(pipeline, run_state, region))
    };
    let in_the_log = pipeline.nodes.iter().filter_map(|def| {
        let node = run_state.nodes.get(&def.id).filter(|n| n.pruned)?;
        let reason = node.skip_reason.clone()?;
        is_current(&def.id, node.iter).then(|| (def.id.clone(), reason))
    });
    let to_come = unreachable_nodes(pipeline, run_state, frontmatter_by_node, vars);
    let to_come = to_come.into_iter().map(|skip| (skip.node_id, skip.reason));
    let mut ends = pipeline.nodes.iter();
    let end = ends.find(|n| n.node_type == NodeType::End);
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    in_the_log
        .chain(to_come)
        .filter(|(_, reason)| reason.starts_with(REQUIRED_INPUT))
        .filter(|(id, _)| end.is_some_and(|end| laps.leads_unplayed(id, &end.id)))
        .collect()
}

pub(super) fn closed_inputs_note(closed: &[(String, String)]) -> String {
    if closed.is_empty() {
        return String::new();
    }
    let reasons = closed.iter().map(|(_, reason)| format!("\n  - {reason}"));
    format!(" Closed inputs:{}", reasons.collect::<String>())
}

/// Does `edge` bring its target the input `name`? An edge that carries several
/// outputs brings one input for each, named after it.
fn brings(edge: &EdgeDef, name: &str) -> bool {
    let mut inputs = edge.emergent_inputs().into_iter();
    edge.target.port == name || inputs.any(|(_, input)| input == name)
}

impl<'a> Laps<'a> {
    /// Does a way lead from `from` to `to` through nodes that have not run, in the
    /// lap in progress for a member of a bounded loop? Past a node that ran, the
    /// Run went on: what follows is up to that node.
    pub(super) fn leads_unplayed(self, from: &str, to: &str) -> bool {
        let has_run = |id: &str| {
            let region = bounded_region_for_member(self.pipeline, id);
            let lap = region.map_or(1, |r| lap_in_progress(self.pipeline, self.run_state, r));
            self.settled_at(id, lap)
        };
        let mut seen = HashSet::from([from]);
        let mut queue = vec![from];
        while let Some(id) = queue.pop() {
            for edge in self.pipeline.edges.iter().filter(|e| e.source.node == id) {
                let target = edge.target.node.as_str();
                if target == to {
                    return true;
                }
                if !has_run(target) && seen.insert(target) {
                    queue.push(target);
                }
            }
        }
        false
    }

    /// The required inputs of `node_id` that an edge feeds before its first run,
    /// and what becomes of each.
    fn required_inputs<'f>(
        self,
        node_id: &str,
        firing: &'f dyn Fn(&EdgeDef) -> bool,
    ) -> impl Iterator<Item = (&'a Port, Arrival)> + use<'a, 'f> {
        let node = self.pipeline.nodes.iter().find(|n| n.id == node_id);
        let ports = node
            .into_iter()
            .flat_map(|n| n.inputs.iter().map(move |port| (n.id.as_str(), port)))
            .filter(|(_, port)| port.required);
        ports.filter_map(move |(id, port)| {
            let edges = self.pipeline.edges.iter();
            let arrival = edges
                .filter(|e| e.target.node == id && brings(e, &port.name))
                .filter(|e| edge_counts(self.pipeline, self.run_state, e))
                .filter(|e| !self.feeds_back(e))
                .map(|e| match firing(e) {
                    true => Arrival::Arrived,
                    false => self.arrival(e),
                })
                .max()?;
            Some((port, arrival))
        })
    }

    fn is_forced(self, node_id: &str) -> bool {
        a_forced_route_leads_to(
            self.pipeline,
            self.run_state,
            node_id,
            self.frontmatter_by_node,
            self.vars,
        )
    }

    /// Does `edge` come from a node that only runs after its target? It delivers
    /// from the target's second run on, so its input holds and closes nothing.
    fn feeds_back(self, edge: &EdgeDef) -> bool {
        let (source, target) = (edge.source.node.as_str(), edge.target.node.as_str());
        source == target
            || bounded_region_reentered_by_edge(self.pipeline, source, target).is_some()
            || !self.reached_without(source, target)
    }

    /// Does a way lead to `source` without going through `target`: from the entry
    /// of the loop they share, or else from a node nothing feeds?
    fn reached_without(self, source: &str, target: &str) -> bool {
        let region = shared_region(self.pipeline, source, target);
        let entry = region.and_then(|r| entry(self.pipeline, r));
        let mut seen = HashSet::from([source, target]);
        let mut queue = vec![source];
        while let Some(id) = queue.pop() {
            let mut into = self
                .pipeline
                .edges
                .iter()
                .filter(|e| e.target.node == id)
                .map(|e| e.source.node.as_str())
                .peekable();
            if entry == Some(id) || (region.is_none() && into.peek().is_none()) {
                return true;
            }
            for from in into {
                if region.is_none_or(|r| is_member(r, from)) && seen.insert(from) {
                    queue.push(from);
                }
            }
        }
        false
    }

    /// Between two members of a loop: in the lap in progress, the only one the
    /// target reads.
    fn arrival(self, edge: &EdgeDef) -> Arrival {
        let (pipeline, run_state) = (self.pipeline, self.run_state);
        let (source, target) = (edge.source.node.as_str(), edge.target.node.as_str());
        // Followed for another member: its own source may never have run.
        if edge.limit && self.fired(edge) {
            return Arrival::Arrived;
        }
        let Some(region) = shared_region(pipeline, source, target) else {
            return self.arrival_from_outside(edge);
        };
        let lap = lap_in_progress(pipeline, run_state, region);
        if self.settled_at(source, lap) {
            return match self.fired(edge) {
                true => Arrival::Arrived,
                false => Arrival::Closed,
            };
        }
        let to_come = self.still_to_come(region, lap, Some(target));
        match to_come.contains(source) {
            true => Arrival::OnItsWay,
            false => Arrival::Closed,
        }
    }

    fn arrival_from_outside(self, edge: &EdgeDef) -> Arrival {
        let (pipeline, run_state) = (self.pipeline, self.run_state);
        let (fields, vars) = (self.frontmatter_by_node, self.vars);
        let source = edge.source.node.as_str();
        // A collection delivers once, when its barrier fired, even with no item.
        // Between two of its members each item is routed on its own.
        let collection = collection_region_for_member(pipeline, source);
        let within = collection.is_some_and(|r| is_member(r, &edge.target.node));
        let states = &run_state.collection_states;
        if collection.is_some_and(|r| states.get(&r.id).is_some_and(|c| c.done)) {
            return Arrival::Arrived;
        }
        if edge_is_dead(pipeline, run_state, edge, fields, vars, &mut HashSet::new()) {
            return Arrival::Closed;
        }
        // `Start` never runs; a `loop` or a `switch` routes by port, not by `when:`.
        let mut nodes = pipeline.nodes.iter();
        let routes_apart = nodes.any(|n| {
            let kind = &n.node_type;
            n.id == source && matches!(kind, NodeType::Start | NodeType::Loop | NodeType::Switch)
        });
        let settled = run_state
            .node_status(source)
            .is_some_and(|status| status.is_settled_complete());
        let fired = collection.is_none() && settled && self.fired(edge);
        if routes_apart || within || fired {
            Arrival::Arrived
        } else {
            Arrival::OnItsWay
        }
    }
}
