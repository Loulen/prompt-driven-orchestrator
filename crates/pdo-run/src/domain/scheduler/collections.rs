//! A `kind: collection` region's barrier, and what a node waits on upstream. Its
//! fan-out: [`super::collection_entry`].

use super::*;

/// Evaluates the BARRIER of a `kind: collection` region (ADR-0011): once every
/// member has completed every lap `1..=total`, emit `CollectionDone` and fire the
/// region's exits once. Must be called on freshly projected state.
///
/// An exit target fed by other edges too is a convergence (ADR-0082): the
/// barrier resolves the region's edges into it, and the target starts only once
/// its other incoming edges are resolved as well. `frontmatter_by_node` (every
/// completed producer's frontmatter) and `vars` are what tell those edges
/// resolved; the edge that resolves last spawns it.
pub fn evaluate_collection_barrier(
    pipeline: &PipelineDef,
    run_state: &RunState,
    region: &pdo_pipeline::domain::pipeline::LoopRegion,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let mut actions = Vec::new();

    let collection_state = match run_state.collection_states.get(region.id.as_str()) {
        Some(cs) if !cs.done => cs,
        _ => return actions,
    };

    if !every_lap_settled(run_state, region, collection_state.total_items) {
        return actions;
    }

    actions.push(SchedulerAction::CollectionDone {
        region_id: region.id.clone(),
    });
    actions.extend(collection_barrier_spawns(
        pipeline,
        run_state,
        region,
        frontmatter_by_node,
        vars,
        &[],
    ));

    actions
}

/// Has every member of `region` completed every lap `1..=total`?
fn every_lap_settled(
    run_state: &RunState,
    region: &pdo_pipeline::domain::pipeline::LoopRegion,
    total: i64,
) -> bool {
    let completed_iters: HashSet<i64> = (1..=total)
        .filter(|i| {
            region.members.iter().all(|member| {
                run_state.nodes.get(member.as_str()).is_some_and(|n| {
                    n.iterations
                        .iter()
                        .any(|it| it.iter == *i && it.status.is_settled_complete())
                })
            })
        })
        .collect();
    crate::domain::loop_region::collection_barrier_reached(total, &completed_iters)
}

/// What the barriers already fired ask for, replayed for the end of the Run
/// ([`end_reached_action`]): the generic routing skips the exits of a
/// collection, and its barrier fires once. A region with a lap run again since
/// and not settled (stopped, failed) asks for nothing.
pub(super) fn replay_fired_barriers(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    pipeline
        .loops
        .iter()
        .filter(|region| {
            run_state
                .collection_states
                .get(region.id.as_str())
                .is_some_and(|cs| cs.done && every_lap_settled(run_state, region, cs.total_items))
        })
        .flat_map(|region| {
            collection_barrier_spawns(pipeline, run_state, region, frontmatter_by_node, vars, &[])
        })
        .collect()
}

/// What the barrier of `region` fires: its exit targets whose every other
/// incoming edge is resolved, with the region's own edges resolved by the
/// barrier itself ([`upstream_resolved`]). A target still waiting on another
/// branch — a bounded loop that has not exited, a producer still running — is
/// left to that branch: its routing spawns the target once the region reads
/// `done`. A target in a bounded loop already entered, reset by a Retry, starts
/// at that loop's current lap ([`dispatcher::reset_member_lap`]). A target that
/// is another collection, fed its list by an ordinary producer, fans it out.
/// `settled`: the other collections whose barrier fires in this very pass.
///
/// `End` reached by an unconditional `reason:` halts the Run instead
/// ([`collection_halt`]), without waiting for the other branches into it: a
/// blocked exit, not a completion (ADR-0006).
pub(super) fn collection_barrier_spawns(
    pipeline: &PipelineDef,
    run_state: &RunState,
    region: &pdo_pipeline::domain::pipeline::LoopRegion,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
    settled: &[&str],
) -> Vec<SchedulerAction> {
    let end_node_id = pipeline
        .nodes
        .iter()
        .find(|n| n.node_type == NodeType::End)
        .map(|n| n.id.as_str());
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    let settled = &[settled, &[region.id.as_str()]].concat()[..];
    let mut halt = collection_halt(laps, region);
    let mut actions = Vec::new();
    for target in crate::domain::loop_region::collection_barrier_targets(pipeline, region) {
        let into_end = end_node_id == Some(target.as_str());
        // Before `upstream_resolved`: a halt waits for no other branch.
        if let Some(halt) = halt.take_if(|_| into_end) {
            actions.push(halt);
            continue;
        }
        let own_list = crate::domain::loop_region::collection_region_for_member(pipeline, &target)
            .filter(|next| fans_out_after(laps, next, region));
        if let Some(next) = own_list {
            actions.extend(handle_collection_entry(laps, next, None, settled));
        } else if !upstream_resolved(laps, &target, None, settled) {
            continue;
        } else if into_end {
            actions.push(SchedulerAction::Complete);
        } else {
            let lap = dispatcher::reset_member_lap(pipeline, run_state, &target);
            actions.push(SchedulerAction::Spawn {
                node_id: target,
                iter: lap.unwrap_or(1),
            });
        }
    }
    actions
}

/// The key, in a per-node frontmatter map, of what `node_id`, a member of a
/// collection, wrote for the first item: under its own id, the map holds its
/// last lap started. No node id contains a `/`.
pub fn first_item_key(node_id: &str) -> String {
    format!("{node_id}/iter-1")
}

/// The `Halt` of the first edge from `region` into `End` with a `reason:` and no
/// condition, its fields read on the first item of the list, whichever ended
/// last. On an empty list there is none to read, whatever file an earlier,
/// longer list left: the fields stay as written.
fn collection_halt(
    laps: Laps<'_>,
    region: &pdo_pipeline::domain::pipeline::LoopRegion,
) -> Option<SchedulerAction> {
    let (pipeline, run_state) = (laps.pipeline, laps.run_state);
    let end = pipeline
        .nodes
        .iter()
        .find(|n| n.node_type == NodeType::End)?;
    let (source, reason) = pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == end.id && region.members.contains(&e.source.node))
        .filter(|e| e.when.is_none() && !e.is_else)
        .find_map(|e| Some((e.source.node.as_str(), e.reason.as_deref()?)))?;
    // No state yet: this very pass found the list empty.
    let has_items = run_state
        .collection_states
        .get(region.id.as_str())
        .is_some_and(|cs| cs.total_items > 0);
    let empty = HashMap::new();
    let fields = laps
        .frontmatter_by_node
        .get(&first_item_key(source))
        .filter(|_| has_items)
        .unwrap_or(&empty);
    let vars = vars_read_by(pipeline, run_state, source, laps.vars);
    Some(halt_at_end(reason, source, 1, &vars, fields))
}

pub(super) fn check_all_upstream_completed(
    pipeline: &PipelineDef,
    run_state: &RunState,
    target_node_id: &str,
    just_completed_node_id: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> bool {
    upstream_resolved(
        Laps::new(pipeline, run_state, frontmatter_by_node, vars),
        target_node_id,
        Some(just_completed_node_id),
        &[],
    )
}

/// Is every incoming edge of `target_node_id` resolved (ADR-0082) — fired, or
/// dead ([`feeder_resolved`])?
fn upstream_resolved(
    laps: Laps<'_>,
    target_node_id: &str,
    just_completed: Option<&str>,
    settled: &[&str],
) -> bool {
    let (pipeline, run_state) = (laps.pipeline, laps.run_state);
    // Forward preconditions only: a self-edge can never be satisfied before the
    // node's own first run, and a bounded-region back-edge (member -> entry)
    // belongs to `handle_region_reentry`. Counting either as an upstream blocker
    // makes the join unsatisfiable and stalls the run silently.
    let upstream: HashSet<&str> = pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == target_node_id)
        .filter(|e| e.source.node != target_node_id)
        // ADR-0086: an on-demand node not launched yet holds no barrier.
        .filter(|e| crate::domain::on_demand::edge_counts(pipeline, run_state, e))
        .filter(|e| {
            crate::domain::loop_region::bounded_region_reentered_by_edge(
                pipeline,
                &e.source.node,
                target_node_id,
            )
            .is_none()
        })
        .map(|e| e.source.node.as_str())
        .collect();
    upstream
        .iter()
        .all(|src| feeder_resolved(laps, src, target_node_id, just_completed, settled))
}

/// Are the edges from `src` into `target` resolved? `just_completed` is the
/// producer whose completion is being routed (its edge is the one firing);
/// `settled` the collection regions whose barrier is firing now, their `done` not
/// projected yet.
pub(super) fn feeder_resolved(
    laps: Laps<'_>,
    src: &str,
    target: &str,
    just_completed: Option<&str>,
    settled: &[&str],
) -> bool {
    let Laps {
        pipeline,
        run_state,
        frontmatter_by_node,
        vars,
    } = laps;
    // A collection-region member upstream is a BARRIER input: it counts as
    // completed only once the whole region is done. A per-lap completion (or a
    // stale `Completed` status mid-fan-out) must not satisfy the join early.
    // A region whose branch was not taken never fires it, and holds nothing.
    if let Some(region) = crate::domain::loop_region::collection_region_for_member(pipeline, src) {
        return settled.contains(&region.id.as_str()) || collection_settled(laps, region, src);
    }
    // Every lap has its own fan-in: a member settled on an earlier lap, still
    // to come in this one, holds the target; one that cannot come does not.
    let owes = laps.owes_this_lap(src, target, just_completed);
    if owes == Some(true) {
        return false;
    }
    if just_completed == Some(src) || owes == Some(false) {
        return true;
    }
    if run_state
        .nodes
        .get(src)
        .is_some_and(|n| n.status.is_settled_complete())
    {
        // A bounded-loop member settled on an intermediate lap whose edge
        // here did not fire is not resolved: a later lap can still fire it.
        return !loop_exit_pending(pipeline, run_state, src, target, frontmatter_by_node, vars);
    }
    // ADR-0011 ("jamais de stall silencieux"): a convergence target (any
    // node fed by several edges) must not wait forever on an upstream branch that is dead — a
    // non-firing conditional/`else` edge, or a transitively-dead producer.
    // Such a branch never appears in `run_state` and never completes, so we
    // treat its edge as resolved rather than a blocker.
    let mut visiting = HashSet::new();
    is_node_dead(
        pipeline,
        run_state,
        src,
        frontmatter_by_node,
        vars,
        &mut visiting,
    )
}
