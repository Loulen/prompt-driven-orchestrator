//! How a Run ends when nodes it launched are still alive (ADR-0086): the
//! « Attente des nœuds lancés » defers the completion at `End`, and the end
//! is evaluated again when a later completion leaves no started node alive.

use super::*;
use crate::domain::loop_region::bounded_region_reentered_by_edge;
use crate::domain::on_demand::{edge_counts, is_unlaunched, started_nodes_alive};
use crate::domain::state::RunStatus;
use pdo_pipeline::domain::pipeline::{EdgeDef, LoopKind};

/// Hold the end of a Run that waits for its started nodes: drop the action
/// that ends it (`Complete`, or the `Halt` of an edge into `End` with a
/// `reason:`) while a node is still `running`, `waiting` or `awaiting_user`,
/// or this very pass spawns one; once none is, a `Halt` dropped earlier wins
/// over a `Complete` ([`deferred_halt_wins`]). A pipeline that does not wait
/// gets its actions back untouched — the Run ends at `End`, as before. Every
/// emitter of an end that a last node can trigger goes through here.
pub fn defer_end_for_started_nodes(
    pipeline: &PipelineDef,
    run_state: &RunState,
    mut actions: Vec<SchedulerAction>,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    if !pipeline.wait_for_started_nodes || !actions.iter().any(ends_the_run) {
        return actions;
    }
    let spawns = actions
        .iter()
        .any(|a| matches!(a, SchedulerAction::Spawn { .. }));
    if spawns || started_nodes_alive(run_state) > 0 {
        actions.retain(|a| !ends_the_run(a));
    }
    deferred_halt_wins(pipeline, run_state, actions, frontmatter_by_node, vars)
}

/// Turn a `Complete` into the `Halt` the Run deferred while it waited for its
/// started nodes: the last of them may reach `End` without a `reason:`, and
/// must not complete the Run over the reason another producer left on
/// (CORE-665). A pass that halts by itself, or a Run that still waits, is left
/// as it is.
fn deferred_halt_wins(
    pipeline: &PipelineDef,
    run_state: &RunState,
    mut actions: Vec<SchedulerAction>,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    if !pipeline.wait_for_started_nodes
        || !actions.contains(&SchedulerAction::Complete)
        || actions.iter().any(is_halt)
        || started_nodes_alive(run_state) > 0
    {
        return actions;
    }
    let halt = ends_of_settled_producers(pipeline, run_state, frontmatter_by_node, vars)
        .into_iter()
        .find(is_halt);
    if let Some(halt) = halt {
        for action in &mut actions {
            if *action == SchedulerAction::Complete {
                *action = halt.clone();
            }
        }
    }
    actions
}

/// The `Halt` of an edge `source -> End` that carries a `reason:`, rendered
/// with the lap, the variables and the frontmatter fields the routing read.
pub(super) fn halt_at_end(
    reason: &str,
    source: &str,
    iter: i64,
    vars: &HashMap<String, serde_yaml::Value>,
    fields: &HashMap<String, serde_yaml::Value>,
) -> SchedulerAction {
    SchedulerAction::Halt {
        message: condition::render_halt_message(
            reason,
            &condition::HaltContext {
                iter,
                node_id: source.to_string(),
                variables: vars.clone(),
                fields: fields.clone(),
            },
        ),
    }
}

pub(super) fn is_halt(action: &SchedulerAction) -> bool {
    matches!(action, SchedulerAction::Halt { .. })
}

pub(super) fn ends_the_run(action: &SchedulerAction) -> bool {
    *action == SchedulerAction::Complete || is_halt(action)
}

/// The end of the Run, evaluated again after a completion that did not reach
/// `End` itself: the completion of the last started node of a Run that waits
/// for them, or of a node launched after the Run went past `End` (an on-demand
/// node, a Retry), which re-opened it.
///
/// `Some` once the Run is `Running`, no started node is alive and the routing
/// of a settled producer of `End` — replayed as it ran, forced routes, Switch
/// ports and regions included — ends the Run: `Halt` when one of them halts,
/// `Complete` otherwise. `None` while the Run has not reached `End`, so a Run
/// in mid-course is never ended here.
pub fn end_reached_action(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Option<SchedulerAction> {
    if run_state.status != RunStatus::Running || started_nodes_alive(run_state) > 0 {
        return None;
    }
    let ends = ends_of_settled_producers(pipeline, run_state, frontmatter_by_node, vars);
    ends.iter()
        .find(|a| is_halt(a))
        .or_else(|| ends.first())
        .cloned()
}

/// How the routing of each settled producer of `End`, the exit of each bounded
/// loop that left, the barrier of each closed collection and the `done` port of
/// each legacy loop, replayed as they ran, end the Run: one `Halt` or
/// `Complete` per edge that reaches it, none while the Run has not reached
/// `End`.
fn ends_of_settled_producers(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let Some(end) = pipeline.nodes.iter().find(|n| n.node_type == NodeType::End) else {
        return Vec::new();
    };
    let end_id = end.id.clone();
    // The producers that may route to `End`: the sources of its edges, and the
    // sources a `force_route` sends there. A Switch routes by the branch it
    // chose, through the producer it was evaluated for.
    let mut producers: Vec<String> = pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == end_id)
        .map(|e| e.source.node.clone())
        .chain(
            run_state
                .forced_routes
                .iter()
                .filter(|(_, target)| **target == end_id)
                .map(|(source, _)| source.clone()),
        )
        .collect();
    producers.sort();
    producers.dedup();

    let empty = HashMap::new();
    let mut ends = Vec::new();
    for producer in producers {
        if let Some(switch) = run_state.switch_states.get(&producer) {
            // The Switch already chose: its edge into `End` on the chosen port
            // is the one routing took.
            let routed = pipeline.edges.iter().find(|e| {
                e.source.node == switch.switch_node_id
                    && e.target.node == end_id
                    && e.source.carries(&switch.chosen_branch)
            });
            if let Some(edge) = routed {
                if check_all_upstream_completed(
                    pipeline,
                    run_state,
                    &end_id,
                    &producer,
                    frontmatter_by_node,
                    vars,
                ) {
                    ends.push(match &edge.reason {
                        Some(reason) => halt_at_end(reason, &producer, 1, vars, &empty),
                        None => SchedulerAction::Complete,
                    });
                }
            }
            continue;
        }
        if !is_settled_producer(pipeline, run_state, &producer) {
            continue;
        }
        let fields = frontmatter_by_node.get(&producer).unwrap_or(&empty);
        ends.extend(
            route_outgoing_edges(
                pipeline,
                run_state,
                &producer,
                vars,
                fields,
                frontmatter_by_node,
                None,
            )
            .into_iter()
            .filter(ends_the_run),
        );
    }
    ends.extend(
        replay_fired_barriers(pipeline, run_state, frontmatter_by_node, vars)
            .into_iter()
            .chain(replay_done_loops(pipeline, run_state, vars))
            .chain(replay_left_loops(
                pipeline,
                run_state,
                frontmatter_by_node,
                vars,
                None,
            ))
            .filter(ends_the_run),
    );
    ends
}

/// Has `producer` settled, so its routing into `End` counts? A node settles
/// on its completion. `Start` never gets a NodeRun: it is settled as soon as
/// the Run starts, so a `Start → End` edge reaches `End` at once (CORE-142) —
/// unless a node the Run launched did not end well (stopped, interrupted,
/// failed): the Run then stays open for its Retry rather than complete
/// around it.
fn is_settled_producer(pipeline: &PipelineDef, run_state: &RunState, producer: &str) -> bool {
    let is_start = pipeline
        .nodes
        .iter()
        .any(|n| n.id == producer && n.node_type == NodeType::Start);
    if is_start {
        return run_state
            .nodes
            .values()
            .all(|n| n.status.is_settled_complete());
    }
    run_state
        .nodes
        .get(producer)
        .is_some_and(|n| n.status.is_settled_complete())
}

/// Can a route forced to `End` still arrive, so `End` is not dead whatever the
/// pipeline's edges say? Forced from a node: once the node has settled, or while
/// it still can. Forced from a bounded region: while one of its members can
/// still settle; once the loop left, [`replay_left_loops`] says whether it took
/// the route. A route that can never arrive must not hide the `unrouted` park
/// (ADR-0011), nor one forced from a legacy `loop` or `switch` node, which the
/// end of the Run does not replay.
pub(super) fn forced_end_is_live(
    pipeline: &PipelineDef,
    run_state: &RunState,
    end_id: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> bool {
    let can_settle = |id: &str| {
        let mut visiting = HashSet::new();
        can_settle(
            pipeline,
            run_state,
            id,
            frontmatter_by_node,
            vars,
            &mut visiting,
        )
    };
    run_state
        .forced_routes
        .iter()
        .filter(|(_, target)| *target == end_id)
        .any(|(source, _)| {
            if let Some(node) = pipeline.nodes.iter().find(|n| n.id == *source) {
                return !matches!(node.node_type, NodeType::Loop | NodeType::Switch)
                    && can_settle(source);
            }
            pipeline
                .loops
                .iter()
                .filter(|r| r.id == *source && r.kind == LoopKind::Bounded)
                .flat_map(|r| &r.members)
                .any(|m| {
                    let settled = run_state
                        .node_status(m)
                        .is_some_and(|status| status.is_settled_complete());
                    !settled && can_settle(m)
                })
        })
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
