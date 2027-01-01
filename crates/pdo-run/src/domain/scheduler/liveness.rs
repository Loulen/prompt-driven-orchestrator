//! Which nodes can never run any more: dead edges and dead nodes.

use super::*;
use pdo_pipeline::domain::pipeline::LoopRegion;

/// Returns `true` when `node_id` is **dead** for this run (ADR-0006 addendum): it
/// has incoming edges and every one of them is dead — its producer completed and
/// the edge did not fire, or the producer is itself dead. Death propagates
/// downstream, up to and including `End` (which is how an unrouted convergence is
/// detected instead of stalling silently). It is alive only if a live producer
/// leads to it: `seen` holds the nodes already asked, so a cycle never keeps
/// itself alive.
///
/// Conservative on purpose: any still-live incoming edge means NOT dead, so the
/// convergence keeps waiting. A node present in `run_state`, with no incoming
/// edges, or that a forced route leads to, is never dead; nor is a legacy `loop`
/// node whose body has started, whichever branch started it: its `done` comes.
pub(super) fn is_node_dead(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
    seen: &mut HashSet<String>,
) -> bool {
    if run_state.nodes.contains_key(node_id)
        || (is_loop_node(pipeline, node_id) && body_has_started(pipeline, run_state, node_id))
    {
        return false;
    }
    // Asked already: what could keep it alive was found then, or is being looked
    // for by a caller up the walk, or is what that caller must do without.
    if !seen.insert(node_id.to_string()) {
        return true;
    }
    if a_forced_route_leads_to(pipeline, run_state, node_id, frontmatter_by_node, vars) {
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
        return false;
    }

    incoming
        .iter()
        .all(|edge| edge_is_dead(pipeline, run_state, edge, frontmatter_by_node, vars, seen))
}

/// True when `src` is a member of a bounded loop region **still iterating** at its
/// just-completed lap: the region has a later lap to run ([`last_lap_to_run`]), and
/// either a back-edge fired this lap ([`Laps::goes_round_again`], one of an earlier
/// lap says nothing of it) or the region is still in flight
/// ([`crate::domain::loop_region::bounded_region_in_flight`]: a member at work, a
/// lap started that a member has not reached), or a member still has to start in
/// the lap in progress ([`Laps::a_member_is_due`]), or one that failed or was
/// stopped holds that lap ([`cut_short_before`]).
///
/// [`edge_is_dead`] must consult this before pruning a member's exit edge: an exit
/// that did not fire on lap N of a live loop is not permanently dead, since lap N+1
/// can fire it. Without the guard the sweep confuses "not yet reached" with
/// "unreachable", auto-skips a node hanging off the loop's exit, and completes the
/// run with a lap in flight.
pub(super) fn bounded_loop_still_iterating(laps: Laps<'_>, src: &str) -> bool {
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
    let last_lap = last_lap_to_run(pipeline, run_state, region, laps.vars);
    if run_state.nodes.get(src).map_or(1, |n| n.iter) >= last_lap {
        return false;
    }
    let max_iter = effective_region_max_iter(run_state, region, laps.vars);
    laps.goes_round_again(region, max_iter)
        || crate::domain::loop_region::bounded_region_in_flight(pipeline, region, run_state)
        || laps.a_member_is_due(region)
        || cut_short_before(laps, region, src)
}

/// Is the lap in progress of `region` held short of `src` by a member that failed
/// or was stopped in it? The lap is not over: a Retry of that member takes it up
/// again, and `src` may still run it, as a node that failed outside a loop keeps
/// its edges live.
fn cut_short_before(laps: Laps<'_>, region: &LoopRegion, src: &str) -> bool {
    let lap = lap_in_progress(laps.pipeline, laps.run_state, region);
    let undone = |id: &&str| {
        let node = laps.run_state.nodes.get(*id);
        node.is_some_and(|n| n.iter >= lap && !n.status.is_settled_complete())
    };
    let members = region.members.iter().map(String::as_str);
    let mut queue: Vec<&str> = members.filter(undone).collect();
    let mut to_come: HashSet<&str> = HashSet::new();
    while let Some(source) = queue.pop() {
        for edge in laps.edges_from(source) {
            let target = edge.target.node.as_str();
            if laps.can_start(region, lap, source, target) && to_come.insert(target) {
                queue.push(target);
            }
        }
    }
    to_come.contains(src)
}

/// True when `src`, a settled member of a bounded region, may still feed
/// `target` (outside the region) on a later lap: none of its edges into
/// `target` fired at its latest lap, and the region is still iterating
/// ([`bounded_loop_still_iterating`]). Such an edge is **not resolved** yet
/// (ADR-0082): a convergence it feeds waits for the loop's exit — PASS or
/// exhaustion — instead of starting on the FAIL of an intermediate lap. A « limit
/// reached » edge is pending as long as any member may ask for a lap too many.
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
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    let may_run_out = |e: &pdo_pipeline::domain::pipeline::EdgeDef| {
        e.limit
            && e.source.node == src
            && e.target.node == target
            && !limit_edge_is_dead(laps, e, &mut HashSet::new())
    };
    bounded_loop_still_iterating(laps, src) || pipeline.edges.iter().any(may_run_out)
}

/// Is a single incoming `edge` **dead** — permanently unable to deliver its
/// artifact (ADR-0011)? Separate from [`is_node_dead`] so the reachability
/// auto-skip can reason per required-input port, not only per whole node.
///
/// Dead when the producer is **pruned** ([`RunState::is_pruned`]): its branch
/// was not taken, so none of its edges ever fires (ADR-0082, death propagates
/// downstream). Out of a bounded loop, a member skipped at the last lap is judged
/// as one that did not run it: on the last lap it completed, and only once the
/// loop is over.
///
/// A legacy `loop` node fires its `body` at lap 1 for its `in` port alone: that
/// edge is dead once the port is ([`nobody_enters`]), even when another branch
/// started the body. A `break` it received from outside its body while closed is
/// lost.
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
    seen: &mut HashSet<String>,
) -> bool {
    if edge.limit {
        let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
        return limit_edge_is_dead(laps, edge, seen);
    }
    let src = edge.source.node.as_str();
    if run_state.is_pruned(src) && !leaves_its_loop(pipeline, src, &edge.target.node) {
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
        let target = edge.target.node.as_str();
        if edge.target.port != "in"
            && is_loop_node(pipeline, target)
            && !run_state.loop_states.contains_key(target)
            && !is_in_body(pipeline, target, src)
        {
            return true;
        }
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
        ) {
            return false;
        }
        true
    } else if run_state.nodes.contains_key(src) {
        // Spawned but not settled: outcome undecided, so the edge is still live.
        false
    } else if edge.source.carries("body")
        && is_loop_node(pipeline, src)
        && !has_a_later_lap(run_state, src)
    {
        nobody_enters(pipeline, run_state, src, frontmatter_by_node, vars, seen)
    } else {
        is_node_dead(pipeline, run_state, src, frontmatter_by_node, vars, seen)
    }
}

fn is_loop_node(pipeline: &PipelineDef, node_id: &str) -> bool {
    let mut nodes = pipeline.nodes.iter();
    nodes.any(|n| n.id == node_id && n.node_type == NodeType::Loop)
}

/// Is `loop_id` past its lap 1? Its own laps then start its body.
fn has_a_later_lap(run_state: &RunState, loop_id: &str) -> bool {
    let state = run_state.loop_states.get(loop_id);
    state.is_some_and(|s| s.current_iter > 1)
}

/// Can nothing enter `loop_id` by its `in` port any more: is every edge into it
/// dead? Its `break` port says nothing of it: a body another node feeds too
/// would wait for the loop, and the loop for its body. As in [`is_node_dead`],
/// no such edge at all is not a death.
fn nobody_enters(
    pipeline: &PipelineDef,
    run_state: &RunState,
    loop_id: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
    seen: &mut HashSet<String>,
) -> bool {
    // Its own mark: the walk may also ask whether the loop itself is dead.
    if !seen.insert(format!("{loop_id}:body")) {
        return true;
    }
    let mut entries = pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == loop_id && e.target.port == "in")
        .filter(|e| crate::domain::on_demand::edge_counts(pipeline, run_state, e))
        .peekable();
    entries.peek().is_some()
        && entries.all(|e| edge_is_dead(pipeline, run_state, e, frontmatter_by_node, vars, seen))
}
