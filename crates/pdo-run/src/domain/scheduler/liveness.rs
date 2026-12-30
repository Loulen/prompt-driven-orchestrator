//! Which nodes can never run any more: dead edges, dead nodes, and the nodes the
//! Run can no longer reach.

use super::*;

/// Returns `true` when `node_id` is **dead** for this run (ADR-0006 addendum): it
/// has incoming edges and every one of them is dead — its producer completed and
/// the edge did not fire, or the producer is itself dead. Death propagates
/// downstream, up to and including `End` (which is how an unrouted convergence is
/// detected instead of stalling silently).
///
/// Conservative on purpose: any still-live incoming edge means NOT dead, so the
/// convergence keeps waiting. A node present in `run_state`, with no incoming
/// edges, or that a forced route leads to, is never dead.
pub(super) fn is_node_dead(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
    visiting: &mut HashSet<String>,
) -> bool {
    if run_state.nodes.contains_key(node_id)
        || a_forced_route_leads_to(pipeline, run_state, node_id, frontmatter_by_node, vars)
    {
        return false;
    }
    // Cycle guard: a node re-encountered mid-walk must not prop up its own
    // deadness. Treat the recursion as "not dead via this edge".
    if !visiting.insert(node_id.to_string()) {
        return false;
    }

    // ADR-0086: an edge from an on-demand node not launched yet is absent — it
    // neither keeps the node alive nor kills it. A node fed by such edges alone
    // is not dead: it waits for them.
    let incoming: Vec<&pdo_pipeline::domain::pipeline::EdgeDef> = pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id)
        .filter(|e| crate::domain::on_demand::edge_counts(pipeline, run_state, e))
        .collect();

    if incoming.is_empty() {
        visiting.remove(node_id);
        return false;
    }

    let dead = incoming.iter().all(|edge| {
        edge_is_dead(
            pipeline,
            run_state,
            edge,
            frontmatter_by_node,
            vars,
            visiting,
        )
    });

    visiting.remove(node_id);
    dead
}

/// True when `src` is a member of a bounded loop region **still iterating** at its
/// just-completed lap: the region has not reached its effective `max_iter`, and
/// either a back-edge from `src` fired this lap or the region is still in flight
/// ([`crate::domain::loop_region::bounded_region_in_flight`]: a member at work, a
/// lap started that a member has not reached), or a member still has to start in
/// the lap in progress ([`Laps::a_member_is_due`]).
///
/// [`edge_is_dead`] must consult this before pruning a member's exit edge: an exit
/// that did not fire on lap N of a live loop is not permanently dead, since lap N+1
/// can fire it. Without the guard the sweep confuses "not yet reached" with
/// "unreachable", auto-skips a node hanging off the loop's exit, and completes the
/// run with a lap in flight.
pub(super) fn bounded_loop_still_iterating(
    laps: Laps<'_>,
    src: &str,
    fired: &[&pdo_pipeline::domain::pipeline::EdgeDef],
) -> bool {
    let (pipeline, run_state) = (laps.pipeline, laps.run_state);
    let Some(region) = crate::domain::loop_region::bounded_region_for_member(pipeline, src) else {
        return false;
    };
    // Closed by `end_region`: no lap starts any more, whatever fired.
    if run_state
        .loop_states
        .get(region.id.as_str())
        .is_some_and(|ls| ls.done)
    {
        return false;
    }
    // Force-routed, the region or this member: the route replaces the lap's
    // `when:` edges, so no later lap fires the exit either.
    if run_state.forced_routes.contains_key(region.id.as_str())
        || run_state.forced_routes.contains_key(src)
    {
        return false;
    }
    // Exhausted: `handle_region_reentry` owns the exit at this lap (route or park
    // "exhausted — unrouted"); no future lap will re-fire the edge.
    let max_iter = effective_region_max_iter(run_state, region, laps.vars);
    if run_state.nodes.get(src).map_or(1, |n| n.iter) >= max_iter {
        return false;
    }
    let asks_for_a_lap = if left_by_a_route_since(laps, region, src) {
        !closing_members(laps, region).is_empty()
    } else {
        fired.iter().any(|e| {
            let target = e.target.node.as_str();
            crate::domain::loop_region::bounded_region_reentered_by_edge(pipeline, src, target)
                .is_some()
        })
    };
    asks_for_a_lap
        || crate::domain::loop_region::bounded_region_in_flight(pipeline, region, run_state)
        || laps.a_member_is_due(region)
}

/// True when `src`, a settled member of a bounded region, may still feed
/// `target` (outside the region) on a later lap: none of its edges into
/// `target` fired at its latest lap, and the region is still iterating
/// ([`bounded_loop_still_iterating`]). Such an edge is **not resolved** yet
/// (ADR-0082): a convergence it feeds waits for the loop's exit — PASS or
/// exhaustion — instead of starting on the FAIL of an intermediate lap.
pub(super) fn loop_exit_pending(
    pipeline: &PipelineDef,
    run_state: &RunState,
    src: &str,
    target: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> bool {
    let Some(region) = crate::domain::loop_region::bounded_region_for_member(pipeline, src) else {
        return false;
    };
    if region.members.iter().any(|m| m == target) {
        return false;
    }
    let fired = edges_fired_by(pipeline, run_state, src, frontmatter_by_node, vars);
    if fired.iter().any(|e| e.target.node == target) {
        return false;
    }
    bounded_loop_still_iterating(
        Laps::new(pipeline, run_state, frontmatter_by_node, vars),
        src,
        &fired,
    )
}

/// Is a single incoming `edge` **dead** — permanently unable to deliver its
/// artifact (ADR-0011)? Separate from [`is_node_dead`] so the reachability
/// auto-skip can reason per required-input port, not only per whole node.
///
/// Dead when the producer is **pruned** ([`RunState::is_pruned`]): its branch
/// was not taken, so none of its edges ever fires (ADR-0082, death propagates
/// downstream).
///
/// Live (keep waiting rather than skip) when the producer is still running, is a
/// Switch (routes by port), or is a still-iterating bounded-loop member — see
/// [`bounded_loop_still_iterating`].
pub(super) fn edge_is_dead(
    pipeline: &PipelineDef,
    run_state: &RunState,
    edge: &pdo_pipeline::domain::pipeline::EdgeDef,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
    visiting: &mut HashSet<String>,
) -> bool {
    let src = edge.source.node.as_str();
    if run_state.is_pruned(src) {
        return true;
    }
    let producer = pipeline.nodes.iter().find(|n| n.id == src);
    // A producer the operator **skipped** counts as completed: otherwise control
    // falls to the "spawned but not completed" arm, keeps all its edges live, and
    // hangs any downstream join / `End` on a producer that will never run.
    let producer_completed = run_state
        .nodes
        .get(src)
        .is_some_and(|n| n.status.is_settled_complete());

    if producer_completed {
        // Switch producers route by port, not by `when:`; treat their edges as
        // live (Switch is being retired by ADR-0011 and is outside the
        // conditional-edge convergence path).
        let is_switch = producer.is_some_and(|n| n.node_type == NodeType::Switch);
        if is_switch {
            return false; // live: keep waiting
        }
        let fired = edges_fired_by(pipeline, run_state, src, frontmatter_by_node, vars);
        let this_edge_fired = fired.iter().any(|f| std::ptr::eq(*f, edge));
        if this_edge_fired {
            return false; // live: the edge fired
        }
        if bounded_loop_still_iterating(
            Laps::new(pipeline, run_state, frontmatter_by_node, vars),
            src,
            &fired,
        ) {
            return false;
        }
        true
    } else if run_state.nodes.contains_key(src) {
        // Spawned but not settled: outcome undecided, so the edge is still live.
        false
    } else {
        is_node_dead(
            pipeline,
            run_state,
            src,
            frontmatter_by_node,
            vars,
            visiting,
        )
    }
}

/// Nodes that are **structurally unreachable** and must be auto-skipped so the run
/// does not hang waiting on an input that can never arrive (ADR-0011). Returns
/// `(node_id, reason)`; the reason lands in the skip event (ADR-0049).
///
/// A never-started node qualifies when either (a) every incoming edge is dead, or
/// (b) it declares a `required: true` input port whose every feeding edge is dead —
/// even if the node has other live inputs.
///
/// `Start`/`End`, the structural `Loop`/`Switch` routers and the on-demand nodes
/// (ADR-0086) are never auto-skipped here: `End`-unreachability is the `unrouted` convergence path. A convergence
/// node whose every branch is dead is skipped like any other node (ADR-0082).
pub fn unreachable_nodes(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for node in &pipeline.nodes {
        if run_state.nodes.contains_key(node.id.as_str()) {
            continue;
        }
        if matches!(
            node.node_type,
            NodeType::Start | NodeType::End | NodeType::Loop | NodeType::Switch
        ) {
            continue;
        }
        // ADR-0086: an on-demand node is never skipped by the runtime, even
        // when every upstream died — the user can still launch it.
        if node.on_demand {
            continue;
        }
        let has_incoming = pipeline.edges.iter().any(|e| e.target.node == node.id);
        if !has_incoming {
            continue; // an entry point is never structurally dead
        }

        // Launched whatever its edges say: neither rule applies.
        if a_forced_route_leads_to(pipeline, run_state, &node.id, frontmatter_by_node, vars) {
            continue;
        }

        // Rule (a).
        let mut visiting = HashSet::new();
        if is_node_dead(
            pipeline,
            run_state,
            &node.id,
            frontmatter_by_node,
            vars,
            &mut visiting,
        ) {
            out.push((
                node.id.clone(),
                format!(
                    "structurally unreachable: every incoming edge to '{}' is dead \
                     (its producing branch was not taken)",
                    node.id
                ),
            ));
            continue;
        }

        // Rule (b). An emergent-input node declares no ports and is covered by (a).
        for port in node.inputs.iter().filter(|p| p.required) {
            let feeders: Vec<&pdo_pipeline::domain::pipeline::EdgeDef> = pipeline
                .edges
                .iter()
                .filter(|e| e.target.node == node.id && e.target.port == port.name)
                .filter(|e| crate::domain::on_demand::edge_counts(pipeline, run_state, e))
                .collect();
            if feeders.is_empty() {
                continue;
            }
            let all_dead = feeders.iter().all(|edge| {
                let mut v = HashSet::new();
                edge_is_dead(pipeline, run_state, edge, frontmatter_by_node, vars, &mut v)
            });
            if all_dead {
                out.push((
                    node.id.clone(),
                    format!(
                        "required input '{}' of '{}' is unreachable: every edge feeding it \
                         is dead (its producing branch was not taken)",
                        port.name, node.id
                    ),
                ));
                break;
            }
        }
    }
    out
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
    let mut actions = Vec::new();
    for target in targets {
        let mut producers: Vec<&str> = pipeline
            .edges
            .iter()
            .filter(|e| e.target.node == target && e.source.node != target)
            .map(|e| e.source.node.as_str())
            .filter(|src| {
                !run_state.is_pruned(src)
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
        return vec![unrouted_by_pruning(pruned)];
    }
    defer_end_for_started_nodes(pipeline, run_state, actions, frontmatter_by_node, vars)
}
