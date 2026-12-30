//! The branches not taken: the nodes the Run skips because nothing can start
//! them any more, and what their skip releases.

use super::*;
use crate::domain::loop_region::bounded_region_for_member;
use pdo_pipeline::domain::pipeline::NodeDef;

/// A node the Run skips: its branch was not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreachable {
    pub node_id: String,
    /// The lap it is skipped at: the one in progress for a member of a bounded
    /// loop, 1 elsewhere.
    pub iter: i64,
    /// Lands in the skip event (ADR-0049).
    pub reason: String,
}

/// Nodes that are **structurally unreachable** and must be auto-skipped so the run
/// does not hang waiting on an input that can never arrive (ADR-0011).
///
/// A node qualifies when either (a) it never started and every incoming edge is
/// dead, or (b) a `required: true` input of its can no longer arrive
/// ([`closed_required_input`]), even if it has other live inputs. In a bounded loop
/// (b) is judged at each lap: a member that ran an earlier one is skipped at the
/// lap in progress.
///
/// The skips are cascaded: what is unreachable once those are skipped is listed
/// too, after them. `Start`/`End`, the structural `Loop`/`Switch` routers and the
/// on-demand nodes (ADR-0086) are never auto-skipped here: `End`-unreachability is
/// the `unrouted` convergence path. A convergence node whose every branch is dead
/// is skipped like any other node (ADR-0082).
pub fn unreachable_nodes(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<Unreachable> {
    let found_in = |run: &RunState| -> Vec<Unreachable> {
        let laps = Laps::new(pipeline, run, frontmatter_by_node, vars);
        let nodes = pipeline.nodes.iter();
        nodes.filter_map(|node| laps.unreachable(node)).collect()
    };
    let mut all = found_in(run_state);
    if all.is_empty() {
        return all;
    }
    let mut run = run_state.clone();
    let mut last = all.clone();
    while !last.is_empty() {
        record_skips(&mut run, &last);
        last = found_in(&run);
        // A skip that changes nothing would come back for ever.
        last.retain(|skip| !all.contains(skip));
        all.extend(last.iter().cloned());
    }
    all
}

/// `run` as it reads once `skips` are in its log.
pub(super) fn record_skips(run: &mut RunState, skips: &[Unreachable]) {
    for skip in skips {
        run.prune(&skip.node_id, skip.iter, Some(skip.reason.clone()), "");
    }
}

impl Laps<'_> {
    fn unreachable(self, node: &NodeDef) -> Option<Unreachable> {
        let (pipeline, run_state) = (self.pipeline, self.run_state);
        let id = node.id.as_str();
        let region = bounded_region_for_member(pipeline, id);
        let iter = region.map_or(1, |r| lap_in_progress(pipeline, run_state, r));
        let never_started = !run_state.nodes.contains_key(id);
        // The entry runs every lap: its back-edge starts it.
        let is_behind = region.is_some_and(|r| {
            let node = run_state.nodes.get(id);
            entry(pipeline, r) != Some(id)
                && node.is_some_and(|n| n.status.is_settled_complete() && n.iter < iter)
        });
        let is_control = matches!(
            node.node_type,
            NodeType::Start | NodeType::End | NodeType::Loop | NodeType::Switch
        );
        // ADR-0086: an on-demand node is never skipped by the runtime, even when
        // every upstream died: the user can still launch it. An entry point is
        // never structurally dead.
        if !(never_started || is_behind)
            || is_control
            || node.on_demand
            || !pipeline.edges.iter().any(|e| e.target.node == id)
        {
            return None;
        }
        let (fields, vars) = (self.frontmatter_by_node, self.vars);
        let reason = if let Some(port) = closed_required_input(self, id) {
            format!(
                "{REQUIRED_INPUT} '{port}' of '{id}' is unreachable: every edge feeding it \
                 is dead (its producing branch was not taken)"
            )
        } else if never_started
            && !a_forced_route_leads_to(pipeline, run_state, id, fields, vars)
            && is_node_dead(pipeline, run_state, id, fields, vars, &mut HashSet::new())
        {
            format!(
                "structurally unreachable: every incoming edge to '{id}' is dead \
                 (its producing branch was not taken)"
            )
        } else {
            return None;
        };
        Some(Unreachable {
            node_id: node.id.clone(),
            iter,
            reason,
        })
    }
}

/// What the pruning of `pruned` releases (ADR-0082): a pruned node fires no
/// edge, so a convergence that was only waiting on it — `End` included — is not
/// reached through it. It is reached by the routing of its **live** producers:
/// their edges into it are replayed here, now that the pruned branch is
/// resolved — the convergence's spawn with what goes with it (a region's lap,
/// a collection's fan-out, a Switch's routing), or the end of the Run.
///
/// Only the targets of the pruned nodes' edges are considered, and only those
/// not launched yet; a target every edge of which is dead is pruned in turn,
/// never released. Deferred like any end of the Run (ADR-0086). When nothing is
/// released and the pruning left `End` with no live branch, the Run is parked
/// `unrouted` — unless it already is.
pub fn released_by_pruning(
    pipeline: &PipelineDef,
    run_state: &RunState,
    pruned: &[String],
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let mut targets: Vec<&str> = pipeline
        .edges
        .iter()
        .filter(|e| pruned.contains(&e.source.node))
        .map(|e| e.target.node.as_str())
        .filter(|t| !run_state.nodes.contains_key(*t))
        .collect();
    targets.sort_unstable();
    targets.dedup();

    let empty = HashMap::new();
    // In a bounded loop, the members that waited for a skipped one run the lap.
    let mut actions: Vec<SchedulerAction> = Vec::new();
    for skipped in pruned {
        let released = released_in_lap(pipeline, run_state, skipped, frontmatter_by_node, vars);
        for action in released {
            if !actions.contains(&action) {
                actions.push(action);
            }
        }
    }
    for target in targets {
        let mut producers: Vec<&str> = pipeline
            .edges
            .iter()
            .filter(|e| e.target.node == target && e.source.node != target)
            .map(|e| e.source.node.as_str())
            .filter(|src| {
                !run_state.delivers_nothing(src)
                    && run_state
                        .nodes
                        .get(*src)
                        .is_some_and(|n| n.status.is_settled_complete())
            })
            .collect();
        producers.sort_unstable();
        producers.dedup();
        for producer in producers {
            let fields = frontmatter_by_node.get(producer).unwrap_or(&empty);
            for action in route_outgoing_edges(
                pipeline,
                run_state,
                producer,
                vars,
                fields,
                frontmatter_by_node,
                Some(target),
            ) {
                if !actions.contains(&action) {
                    actions.push(action);
                }
            }
        }
    }
    for owed in owed_by_forced_routes(pipeline, run_state, frontmatter_by_node, vars) {
        if !actions.contains(&owed) {
            actions.push(owed);
        }
    }
    // The producers are replayed in no meaningful order: one that halts wins.
    if actions.iter().any(is_halt) {
        actions.retain(|a| *a != SchedulerAction::Complete);
    }
    if actions.is_empty()
        && run_state.status == crate::domain::state::RunStatus::Running
        && end_is_dead(pipeline, run_state, frontmatter_by_node, vars)
    {
        let (by_node, run) = (frontmatter_by_node, run_state);
        return vec![unrouted_by_pruning(pipeline, run, pruned, by_node, vars)];
    }
    defer_end_for_started_nodes(pipeline, run_state, actions, frontmatter_by_node, vars)
}
