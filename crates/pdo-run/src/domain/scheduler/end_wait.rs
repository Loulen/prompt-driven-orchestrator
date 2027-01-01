//! How a Run ends when nodes it launched are still alive (ADR-0086): the
//! « Attente des nœuds lancés » defers the completion at `End`, and the end
//! is evaluated again when a later completion leaves no started node alive.

use super::*;
use crate::domain::on_demand::started_nodes_alive;
use crate::domain::state::RunStatus;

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

/// What the routing of the nodes that settled still asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftToRoute {
    /// To start something: a node, a lap, a collection, or the end of the Run.
    /// The completion of one of them is about to do it.
    Work,
    /// Only to wait for the user, by this action.
    Park(SchedulerAction),
    Nothing,
}

/// Replay the routing of the nodes `settled`, the last one to end first: a park
/// is the one its completion decides, but for a loop to wait for ([`loops_first`]).
/// The skips a completion is about to record count as recorded: they release what
/// waited for them, or close the last way to `End`.
pub fn left_to_route(
    pipeline: &PipelineDef,
    run_state: &RunState,
    settled: &[String],
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> LeftToRoute {
    let empty = HashMap::new();
    let skips = unreachable_nodes(pipeline, run_state, frontmatter_by_node, vars);
    let mut run = run_state.clone();
    record_skips(&mut run, &skips);
    let run_state = &run;
    let skipped = skips.iter().map(|skip| &skip.node_id);
    let mut parks = Vec::new();
    for id in settled.iter().chain(skipped).map(String::as_str) {
        if !pipeline.nodes.iter().any(|def| def.id == id) {
            continue;
        }
        let fields = frontmatter_by_node.get(id).unwrap_or(&empty);
        let (by_node, only) = (frontmatter_by_node, None);
        let routed = route_outgoing_edges(pipeline, run_state, id, vars, fields, by_node, only);
        let released = released_by_completion(pipeline, run_state, id, by_node, vars);
        for action in routed.into_iter().chain(released) {
            if !matches!(action, SchedulerAction::Interrupt { .. }) {
                return LeftToRoute::Work;
            }
            parks.push((id, action));
        }
    }
    loops_first(pipeline, &mut parks);
    match parks.into_iter().next() {
        Some((_, park)) => LeftToRoute::Park(park),
        None => LeftToRoute::Nothing,
    }
}

/// The park of the loop a Run at rest still waits for: a member asked for a lap the
/// caps refuse, and the wait it wrote was lifted, by a Retry of another node, which
/// led nowhere. `None` when the Run reached its `End`, or when a member still has to
/// start in the lap in progress.
///
/// The costs of `run_state` are an input, as for [`refused_loop`].
pub fn refused_loop_at_rest(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Option<SchedulerAction> {
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    let goes_on = pipeline.loops.iter().any(|l| laps.a_member_is_due(l))
        || end_reached_action(pipeline, run_state, frontmatter_by_node, vars).is_some();
    if goes_on {
        return None;
    }
    refused_loop(pipeline, run_state, frontmatter_by_node, vars)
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
