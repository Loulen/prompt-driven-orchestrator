//! A region re-entered by an edge: the next lap, or what its exhaustion routes to.

use super::*;
use crate::domain::loop_region::LapDecision;
use pdo_pipeline::domain::pipeline::EdgeDef;

/// `$1.20`, `$0.0084`: a spend in the budget message, with the front's
/// adaptive precision (4 decimals under $1, `formatCostAmount`).
fn usd_text(usd: f64) -> String {
    if usd.abs() < 1.0 {
        format!("${usd:.4}")
    } else {
        format!("${usd:.2}")
    }
}

/// `$5`, `$2.50`, `$0.0050`: a cap as the region's corner writes it
/// (`formatCostCap`), so the reason and the canvas name the same amount.
fn cap_text(usd: f64) -> String {
    if usd.fract() == 0.0 {
        format!("${usd:.0}")
    } else if usd < 0.01 {
        format!("${usd:.4}")
    } else {
        format!("${usd:.2}")
    }
}

/// The `region_budget_exhausted` park, or `None` when the region has no cap,
/// no known cost yet, or is still under its cap.
///
/// PURE: the **Coût de boucle** is an INPUT, `run_state.loop_costs`, which the
/// interpreter fills from the attributed cost fold (ADR-0058) right before it
/// calls the scheduler. The scheduler never reads a transcript. An unknown cost
/// (`usd: None`) never counts as `$0` and never blocks; a partial cost counts
/// its known part, and the message says so.
fn budget_exhausted(
    run_state: &RunState,
    region: &pdo_pipeline::domain::pipeline::LoopRegion,
    current_iter: i64,
    max_iter: i64,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
) -> Option<SchedulerAction> {
    let cap = effective_region_max_cost(run_state, region, resolved_vars)?;
    let cost = run_state.loop_costs.get(region.id.as_str())?;
    let spent = cost.usd?;
    if spent < cap {
        return None;
    }
    let approx = if cost.estimated { "~" } else { "" };
    let partial = if cost.partial {
        " (partial cost: a member execution has no readable cost, so the known part \
         is a lower bound)"
    } else {
        ""
    };
    Some(SchedulerAction::Interrupt {
        reason_code: crate::domain::state::PARK_REGION_BUDGET_EXHAUSTED.to_string(),
        message: format!(
            "budget reached: bounded region '{id}' reached its cost cap: \
             {approx}{spent} spent of {cap} after lap {current_iter}/{max_iter}{partial}. \
             Its exit was not followed. Raise the cap with set_region_max_cost \
             (max_cost_usd), route the exit with force_route (source '{id}' -> a \
             target), or end the region with end_region.",
            id = region.id,
            spent = usd_text(spent),
            cap = cap_text(cap),
        ),
        region_id: Some(region.id.clone()),
        node_id: None,
    })
}

/// What a back-edge that fired asks of its loop.
pub(super) struct Reentry {
    current_iter: i64,
    max_iter: i64,
    /// Closed by hand, or left by a route forced from the loop itself.
    pub ended: bool,
    /// The lap asked for is open, but none of its nodes was launched.
    opened_only: bool,
    pub decision: LapDecision,
}

impl Reentry {
    pub fn runtime(&self) -> crate::domain::loop_region::RegionRuntime {
        crate::domain::loop_region::RegionRuntime {
            current_iter: self.current_iter,
            max_iter: self.max_iter,
            exhausted: false,
        }
    }
}

/// The decision on a back-edge fired by a member of `region` that ran
/// `source_iter`. `None` when the loop already took that lap.
pub(super) fn decide_reentry(
    laps: Laps<'_>,
    region: &pdo_pipeline::domain::pipeline::LoopRegion,
    source_iter: i64,
) -> Option<Reentry> {
    let run_state = laps.run_state;
    let max_iter = effective_region_max_iter(run_state, region, laps.vars);
    let region_loop_state = run_state.loop_states.get(region.id.as_str());
    let counter = region_loop_state.map(|ls| ls.current_iter).unwrap_or(1);
    // An ended region (`end_region` projected as `done`) never starts another lap —
    // it routes its exit at the current iter, like exhaustion. A `force_route` on
    // the region is likewise an exit-now request: stop looping rather than run out
    // the (possibly just-raised) cap.
    let ended = region_loop_state.is_some_and(|ls| ls.done)
        || run_state.forced_routes.contains_key(region.id.as_str());

    // The lap asked for is open, but none of its nodes was launched (a Pause fell in
    // between, a Retry plays the lap before it again): decided as if it were not.
    let opened_only =
        !ended && counter == source_iter + 1 && lap_never_started(run_state, region, counter);
    let current_iter = if opened_only { source_iter } else { counter };

    // Drop a back-edge from a member that lags the region counter: it represents a
    // lap the region ALREADY took. `reopen_run` re-fires the outgoing edges of
    // *every* settled-complete member in one pass, so a lagging member would spawn
    // the entry a lap ahead of the frontier, forking the loop into two concurrent
    // branches over the same worktree. It relies on every member running the
    // region's lap (`forward_spawn_iter`), or a genuine back-edge would be dropped
    // (#1072). An `ended` region still routes its exit: no lap advances.
    if !ended && current_iter > source_iter {
        return None;
    }

    // A fired back-edge means at least one re-entry was requested this lap.
    let decision = if ended {
        LapDecision::Exhausted
    } else {
        let runtime = crate::domain::loop_region::RegionRuntime {
            current_iter,
            max_iter,
            exhausted: false,
        };
        crate::domain::loop_region::resolve_lap(laps.pipeline, region, &runtime, 1)
    };
    Some(Reentry {
        current_iter,
        max_iter,
        ended,
        opened_only,
        decision,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_region_reentry(
    pipeline: &PipelineDef,
    run_state: &RunState,
    region: &pdo_pipeline::domain::pipeline::LoopRegion,
    entry_id: &str,
    completed_member: &str,
    source_iter: i64,
    frontmatter_fields: &HashMap<String, serde_yaml::Value>,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let mut actions = Vec::new();
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, resolved_vars);

    let Some(reentry) = decide_reentry(laps, region, source_iter) else {
        return actions;
    };
    let runtime = reentry.runtime();
    let Reentry {
        current_iter,
        max_iter,
        ended,
        opened_only,
        decision,
    } = reentry;
    let forced_region_route = run_state.forced_routes.get(region.id.as_str()).cloned();
    match decision {
        LapDecision::NextLap { iter, entry } => {
            // The Plafond de coût is checked HERE, at the same decision point as
            // `max_iter` (which wins when both are reached: the `Exhausted` arm
            // below never consults the cap). Reached => park the Run, never
            // follow the exhaustion exit: that would spend more. Not for a lap
            // already open: it passed the check then, and it may be starting.
            if !opened_only {
                if let Some(park) =
                    budget_exhausted(run_state, region, current_iter, max_iter, resolved_vars)
                {
                    actions.push(park);
                    return actions;
                }
                actions.push(SchedulerAction::LoopIterStarted {
                    loop_node_id: region.id.clone(),
                    iter,
                    max_iter,
                });
            }
            let entry = if entry.is_empty() {
                entry_id.to_string()
            } else {
                entry
            };
            actions.push(SchedulerAction::Spawn {
                node_id: entry,
                iter,
            });
        }
        LapDecision::Exhausted => {
            // #600: a `force_route` on the region overrides the `when:`-based
            // exhaustion routing — spawn the forced target (or complete, if it is
            // `End`), never the "exhausted — unrouted" park. This is the region
            // twin of the node-scoped force route in `evaluate_outgoing_edges_full`.
            if let Some(target) = forced_region_route {
                let producer = (completed_member, frontmatter_fields);
                return launch_forced(laps, &region.id, &target, producer);
            }
            // Closed by hand, it did not run out of laps.
            let runtime = crate::domain::loop_region::RegionRuntime {
                exhausted: !ended,
                ..runtime
            };
            let guard_vars = vars_under_cap(run_state, region, resolved_vars);
            match crate::domain::loop_region::exhaustion_outcome(
                pipeline,
                region,
                &runtime,
                frontmatter_fields,
                &guard_vars,
            ) {
                crate::domain::loop_region::ExhaustionOutcome::Routed(exits) => {
                    let end_node_id = pipeline
                        .nodes
                        .iter()
                        .find(|n| n.node_type == NodeType::End)
                        .map(|n| n.id.as_str());
                    // An exit of a member that never ran brings nothing.
                    let takes_exit = |edge: &EdgeDef| {
                        let source = edge.source.node.as_str();
                        is_member(region, source)
                            && run_state.nodes.contains_key(source)
                            && !run_state.delivers_nothing(source)
                            && crate::domain::loop_region::leaves_exhausted(
                                pipeline,
                                region,
                                source,
                                &runtime,
                                frontmatter_fields,
                                &guard_vars,
                            )
                            .iter()
                            .any(|e| std::ptr::eq(*e, edge))
                    };
                    for exit in exits {
                        let into_end = end_node_id == Some(exit.target.as_str());
                        // A loop is out of laps once its last one is over: another
                        // member may still ask, and what follows reads one of them.
                        if exit.limit && laps.asked_past_the_limit(region).is_empty() {
                            continue;
                        }
                        // The « limit reached » edge brings the output that asked.
                        let source = match exit.limit {
                            true => completed_member,
                            false => exit.source.as_str(),
                        };
                        // A `reason:` halts at once, without waiting for the other
                        // branches into `End`: a blocked exit, not a completion.
                        if let Some(reason) = exit.reason.as_deref().filter(|_| into_end) {
                            actions.push(halt_at_end(
                                reason,
                                source,
                                current_iter,
                                &guard_vars,
                                frontmatter_fields,
                            ));
                            continue;
                        }
                        // A collection starts every item of its list, as when the
                        // edge fires from its own node, once that one has ended.
                        let next = collection_started_at(pipeline, &exit.source, &exit.target);
                        if let Some(next) = next {
                            let own = match source == completed_member {
                                true => Some(frontmatter_fields),
                                false => frontmatter_by_node.get(source),
                            };
                            let producer = own
                                .filter(|_| source == completed_member || laps.has_ended(source))
                                .map(|own| (source, own));
                            actions.extend(handle_collection_entry(laps, next, producer, &[]));
                            continue;
                        }
                        // An exit into a convergence (ADR-0082) starts it only once
                        // its other branches are resolved too: a collection still
                        // fanning out, a sibling still running. Their routing spawns
                        // it when they resolve; the exhausted loop reads resolved then.
                        if !check_all_upstream_completed(
                            pipeline,
                            run_state,
                            &exit.target,
                            completed_member,
                            frontmatter_by_node,
                            resolved_vars,
                        ) || !has_its_required_inputs_with(
                            Laps::new(pipeline, run_state, frontmatter_by_node, resolved_vars),
                            &exit.target,
                            &takes_exit,
                        ) {
                            continue;
                        }
                        if into_end {
                            actions.push(SchedulerAction::Complete);
                            continue;
                        }
                        if exit.limit {
                            actions.extend(laps.start_past_the_limit(region, &exit.target));
                            continue;
                        }
                        actions.push(SchedulerAction::Spawn {
                            node_id: exit.target,
                            iter: 1,
                        });
                    }
                }
                crate::domain::loop_region::ExhaustionOutcome::Unrouted => {
                    // Only the just-completed member's frontmatter is in scope, so
                    // read values only appear where the guard reads one of its fields.
                    let exit_edges = describe_region_exit_edges(
                        pipeline,
                        region,
                        current_iter,
                        frontmatter_fields,
                        &guard_vars,
                    );
                    let (reason_code, message) = if ended {
                        (
                            crate::domain::state::PARK_REGION_ENDED_UNROUTED,
                            closed_unrouted(
                                pipeline,
                                &region.id,
                                completed_member,
                                current_iter,
                                &exit_edges,
                            ),
                        )
                    } else {
                        (
                            crate::domain::state::PARK_REGION_EXHAUSTED,
                            format!(
                                "exhausted — unrouted: bounded region '{id}' reached max_iter \
                                 {max_iter} with the continuation condition still true and no \
                                 matching exit edge. Exit edges:\n{exit_edges}\n\
                                 Raise the cap with set_region_max_iter, or route the exit with \
                                 force_route (source '{id}' -> a target).",
                                id = region.id
                            ),
                        )
                    };
                    let cut_short = stopped_members(run_state, region);
                    actions.push(SchedulerAction::Interrupt {
                        reason_code: reason_code.to_string(),
                        message: message + &cut_short,
                        region_id: Some(region.id.clone()),
                        node_id: None,
                    });
                }
            }
        }
        LapDecision::NoReentry => {}
    }

    actions
}

/// The park of a bounded loop out of laps, or closed, on a refusal nobody routed:
/// a Run never completes over one, whatever else reached `End`.
pub fn refused_loop(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Option<SchedulerAction> {
    replay_left_loops(pipeline, run_state, frontmatter_by_node, vars)
        .into_iter()
        .find(is_park_of_a_loop)
}

/// Does `action`, asked by the routing of `source`, start the next lap of a bounded
/// loop, or launch the first node of one already open?
pub fn starts_a_lap(pipeline: &PipelineDef, source: &str, action: &SchedulerAction) -> bool {
    match action {
        SchedulerAction::LoopIterStarted { .. } => true,
        SchedulerAction::Spawn { node_id, .. } => {
            crate::domain::loop_region::bounded_region_reentered_by_edge(pipeline, source, node_id)
                .is_some()
        }
        _ => false,
    }
}
