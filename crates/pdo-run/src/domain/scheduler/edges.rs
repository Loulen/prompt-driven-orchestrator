//! What a completed node's outgoing edges ask the scheduler to do: spawn, route
//! a switch, enter or re-enter a region, halt, interrupt or complete the Run.

use super::*;

pub fn evaluate_outgoing_edges_with_context(
    pipeline: &PipelineDef,
    run_state: &RunState,
    completed_node_id: &str,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
    frontmatter_fields: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    // Seed the per-node map with the completed node's own frontmatter, or
    // convergence suppression cannot re-evaluate this producer's edges. Other
    // producers fall back to empty frontmatter (treated as live — conservative).
    let mut frontmatter_by_node: HashMap<String, HashMap<String, serde_yaml::Value>> =
        HashMap::new();
    frontmatter_by_node.insert(completed_node_id.to_string(), frontmatter_fields.clone());
    evaluate_outgoing_edges_full(
        pipeline,
        run_state,
        completed_node_id,
        resolved_vars,
        frontmatter_fields,
        &frontmatter_by_node,
    )
}

/// Same as [`evaluate_outgoing_edges_with_context`] but with an explicit
/// per-node frontmatter map, so convergence suppression (ADR-0011) can
/// re-evaluate the conditional edges of *other* completed producers (e.g. the
/// classifier feeding a suppressed `else` branch). THE canonical scheduler entry
/// point — call it per completed producer.
pub fn evaluate_outgoing_edges_full(
    pipeline: &PipelineDef,
    run_state: &RunState,
    completed_node_id: &str,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
    frontmatter_fields: &HashMap<String, serde_yaml::Value>,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
) -> Vec<SchedulerAction> {
    let actions = route_outgoing_edges(
        pipeline,
        run_state,
        completed_node_id,
        resolved_vars,
        frontmatter_fields,
        frontmatter_by_node,
        None,
    );
    // ADR-0086: a Run that waits for its started nodes does not end at `End`
    // while one of them is alive — the last completion ends it.
    defer_end_for_started_nodes(
        pipeline,
        run_state,
        actions,
        frontmatter_by_node,
        resolved_vars,
    )
}

/// What `completed_node_id`'s outgoing edges ask for, before the « Attente
/// des nœuds lancés » defers the end. The end evaluation replays it
/// ([`end_reached_action`]) so `End` is reached exactly as routing reaches it
/// (forced routes, Switch ports, regions included). `only_target` replays the
/// edges into that one node alone, and never parks the Run `unrouted`
/// ([`released_by_pruning`]).
pub(super) fn route_outgoing_edges(
    pipeline: &PipelineDef,
    run_state: &RunState,
    completed_node_id: &str,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
    frontmatter_fields: &HashMap<String, serde_yaml::Value>,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    only_target: Option<&str>,
) -> Vec<SchedulerAction> {
    let mut actions = Vec::new();

    let source_iter = run_state
        .nodes
        .get(completed_node_id)
        .map(|n| n.iter)
        .unwrap_or(1);

    let end_node_id = pipeline
        .nodes
        .iter()
        .find(|n| n.node_type == NodeType::End)
        .map(|n| n.id.as_str());

    // ADR-0011: a `force_route` short-circuits this node's `when:` edges AND the
    // `unrouted` detection below — the point is to unstick a run wedged because no
    // live branch matched. Endpoints are validated by the handler before append,
    // so the target always exists.
    if let Some(target) = run_state.forced_routes.get(completed_node_id) {
        if end_node_id == Some(target.as_str()) {
            actions.push(SchedulerAction::Complete);
        } else {
            actions.push(SchedulerAction::Spawn {
                node_id: target.clone(),
                iter: 1,
            });
        }
        return actions;
    }

    // ADR-0082: a pruned node never ran, so it routes nothing: its edges are
    // dead, what it fed is released by its live siblings (`released_by_pruning`).
    if run_state.is_pruned(completed_node_id) {
        return actions;
    }

    let completed_node = pipeline.nodes.iter().find(|n| n.id == completed_node_id);
    let is_switch = completed_node.is_some_and(|n| n.node_type == NodeType::Switch);

    let matched_port = if is_switch {
        let switch_node = completed_node.unwrap();
        let chosen =
            switch_router::route(switch_node, frontmatter_fields, resolved_vars, source_iter)
                .to_string();
        actions.push(SchedulerAction::SwitchRouted {
            node_id: completed_node_id.to_string(),
            chosen_branch: chosen.clone(),
        });
        Some(chosen)
    } else {
        None
    };

    // Conditional routing on edges (ADR-0011), multi-match: every edge whose
    // `when:` is satisfied fires; an `else` edge fires iff no sibling on the same
    // source port matched. Switch nodes keep their own port-based routing via
    // `matched_port` for backward compatibility.
    let fired_indices: HashSet<usize> = if is_switch {
        // Switch routing is handled by `matched_port`; don't double-gate.
        HashSet::new()
    } else {
        let outgoing: Vec<(usize, &pdo_pipeline::domain::pipeline::EdgeDef)> = pipeline
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.source.node == completed_node_id)
            .collect();
        let edge_refs: Vec<&pdo_pipeline::domain::pipeline::EdgeDef> =
            outgoing.iter().map(|(_, e)| *e).collect();
        let fired =
            edge_router::fired_edges(&edge_refs, frontmatter_fields, resolved_vars, source_iter);
        outgoing
            .iter()
            .filter(|(_, e)| fired.iter().any(|f| std::ptr::eq(*f, *e)))
            .map(|(i, _)| *i)
            .collect()
    };

    for (edge_index, edge) in pipeline.edges.iter().enumerate() {
        if edge.source.node != completed_node_id {
            continue;
        }

        if let Some(ref port) = matched_port {
            if !edge.source.carries(port) {
                continue;
            }
        }

        if (!is_switch && !fired_indices.contains(&edge_index))
            || only_target.is_some_and(|t| t != edge.target.node)
        {
            continue;
        }

        let target_id = &edge.target.node;

        // A member→non-member edge of a `collection` region is a BARRIER exit,
        // owned by `evaluate_collection_barrier`. Don't let the generic path act
        // here: it would spawn downstream / complete the run after the FIRST item.
        if let Some(region) =
            crate::domain::loop_region::collection_region_for_member(pipeline, completed_node_id)
        {
            if !region.members.iter().any(|m| m == target_id) {
                continue;
            }
        }

        if end_node_id == Some(target_id.as_str()) {
            if let Some(raw_msg) = edge.reason.as_deref() {
                actions.push(halt_at_end(
                    raw_msg,
                    completed_node_id,
                    source_iter,
                    resolved_vars,
                    frontmatter_fields,
                ));
            } else if check_all_upstream_completed(
                pipeline,
                run_state,
                target_id,
                completed_node_id,
                frontmatter_by_node,
                resolved_vars,
            ) {
                // `End` is a CONVERGENCE BARRIER, not first-past-the-post: don't
                // complete on the first inbound edge. In a flat parallel fan-out
                // that flipped the whole run `completed` when the fast branch
                // arrived, stranding the sibling `running` with no way back (its
                // late `pdo complete` → 409, and `resume_run` is a no-op on a
                // terminal run). Gate like any convergence: complete only once EVERY
                // inbound edge is resolved (source completed, is the just-completed
                // node, or is a dead branch — so a suppressed conditional path
                // never stalls the run).
                actions.push(SchedulerAction::Complete);
            }
            // else: a sibling edge into `End` is still live. Suppressing keeps `End`
            // unreached, so `is_node_dead` stays false and the unrouted-convergence
            // check below does not misfire.
        } else if let Some(region) = crate::domain::loop_region::bounded_region_reentered_by_edge(
            pipeline,
            completed_node_id,
            target_id,
        ) {
            // Region back-edge (member -> entry): the region engine, not the
            // generic forward-spawn path, governs re-entry — otherwise the entry
            // would be spawned once per fired back-edge and past the bound.
            let region_actions = handle_region_reentry(
                pipeline,
                run_state,
                region,
                target_id,
                completed_node_id,
                source_iter,
                frontmatter_fields,
                frontmatter_by_node,
                resolved_vars,
            );
            // The loop leaves on a `reason:`: an exit without one, listed
            // before this back-edge, must not complete the Run first.
            if region_actions
                .iter()
                .any(|a| matches!(a, SchedulerAction::Halt { .. }))
            {
                actions.retain(|a| *a != SchedulerAction::Complete);
            }
            actions.extend(region_actions);
        } else if let Some(region) = crate::domain::loop_region::collection_region_entered_by_edge(
            pipeline,
            completed_node_id,
            target_id,
        ) {
            // Entry into a `collection` region from outside: the region engine,
            // not the generic forward-spawn path, owns the spawn — it fans the
            // entry out once per item of the frontmatter's `over` list.
            actions.extend(handle_collection_entry(
                pipeline,
                run_state,
                region,
                frontmatter_fields,
                frontmatter_by_node,
                resolved_vars,
            ));
        } else {
            let target_node = pipeline.nodes.iter().find(|n| n.id == *target_id);
            // ADR-0086: an edge never launches an on-demand node.
            if target_node.is_some_and(|n| n.on_demand) {
                continue;
            }
            let is_loop_target = target_node.is_some_and(|n| n.node_type == NodeType::Loop);

            let is_switch_target = target_node.is_some_and(|n| n.node_type == NodeType::Switch);

            if is_switch_target {
                let all_upstream_done = check_all_upstream_completed(
                    pipeline,
                    run_state,
                    target_id,
                    completed_node_id,
                    frontmatter_by_node,
                    resolved_vars,
                );
                if all_upstream_done {
                    let switch_actions = evaluate_outgoing_edges_with_context(
                        pipeline,
                        run_state,
                        target_id,
                        resolved_vars,
                        frontmatter_fields,
                    );
                    actions.extend(switch_actions);
                }
            } else if is_loop_target {
                let loop_actions = handle_loop_input(
                    pipeline,
                    run_state,
                    target_id,
                    &edge.target.port,
                    resolved_vars,
                );
                actions.extend(loop_actions);
            } else {
                let all_upstream_done = check_all_upstream_completed(
                    pipeline,
                    run_state,
                    target_id,
                    completed_node_id,
                    frontmatter_by_node,
                    resolved_vars,
                );

                if all_upstream_done {
                    if let Some(next_iter) = forward_spawn_iter(
                        pipeline,
                        run_state,
                        completed_node_id,
                        target_id,
                        resolved_vars,
                    ) {
                        // A bounded region gets its `loop_states` entry from lap 1,
                        // so "no loop_states entry" means "no loop" and never
                        // "first lap" (ADR-0025 §4). The absent-loop-state guard is
                        // what keeps re-processing this producer from double-seeding.
                        if let Some(region) =
                            crate::domain::loop_region::bounded_region_entered_by_edge(
                                pipeline,
                                completed_node_id,
                                target_id,
                            )
                        {
                            if !run_state.loop_states.contains_key(region.id.as_str())
                                && !actions.iter().any(|a| {
                                    matches!(
                                        a,
                                        SchedulerAction::LoopIterStarted { loop_node_id, .. }
                                            if loop_node_id == &region.id
                                    )
                                })
                            {
                                actions.push(SchedulerAction::LoopIterStarted {
                                    loop_node_id: region.id.clone(),
                                    iter: 1,
                                    max_iter: crate::domain::loop_region::resolve_region_max_iter(
                                        region,
                                        resolved_vars,
                                    ),
                                });
                            }
                        }
                        // #785: two edges of this producer wired to the SAME target
                        // (e.g. `out` and `Chosen design` both → the loop input) must
                        // yield ONE `Spawn`, exactly as the adjacent `LoopIterStarted`
                        // is deduplicated. Without this, the completion path (which
                        // runs `SpawnDedup::InternalOnly`) drove two spawns of the
                        // same `(node, iter)`: the loser hit tmux `duplicate session`
                        // and parked the run `spawn_aborted` over a live winner.
                        let spawn = SchedulerAction::Spawn {
                            node_id: target_id.clone(),
                            iter: next_iter,
                        };
                        if !actions.contains(&spawn) {
                            actions.push(spawn);
                        }
                    }
                }
            }
        }
    }

    if !is_switch && only_target.is_none() {
        actions.extend(unrouted_interrupt(
            pipeline,
            run_state,
            completed_node_id,
            &actions,
            &fired_indices,
            frontmatter_fields,
            frontmatter_by_node,
            resolved_vars,
        ));
    }

    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{graph_text, journal};

    fn parsed(graph: &str) -> PipelineDef {
        let file = graph_text::pipeline(graph).to_string();
        let parsed = pdo_pipeline::domain::pipeline::parse_pipeline(&file);
        parsed.unwrap().pipeline
    }

    /// A command goes over every settled node, the pruned ones too, in no order: a play would see
    /// what this one routes one time in two.
    #[test]
    fn a_pruned_node_routes_nothing() {
        let pipeline = parsed("start -> gen\ngen -> ok when {\"go\": {\"eq\": true}}\nok -> end");
        for (source, routed) in [
            (crate::domain::state::AUTO_SKIP_UNREACHABLE_SOURCE, vec![]),
            (
                crate::domain::state::SKIP_NODE_SOURCE,
                vec![SchedulerAction::Complete],
            ),
        ] {
            let run = journal::run(&format!(
                r#"> run_started
> node_started gen#1
> node_completed gen#1
> node_completed ok#1 {{"skipped": true, "source": "{source}"}}"#
            ));
            let none = HashMap::new();
            let actions = evaluate_outgoing_edges_with_context(&pipeline, &run, "ok", &none, &none);
            assert_eq!(actions, routed, "{source}");
        }
    }

    /// A command goes over the nodes that ended before a loop too: they do not enter it again, on a
    /// later lap or once it is closed.
    #[test]
    fn a_loop_is_entered_once() {
        let graph = r#"
start -> gen
gen -> build
build -> check
check -> build when {"ok": {"eq": false}}
check -> end when {"ok": {"eq": true}}
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 3}
"#;
        let entered = |since: &str| {
            let run = journal::run(&format!(
                "> run_started\n> node_started gen#1\n> node_completed gen#1\n{since}"
            ));
            let none = HashMap::new();
            evaluate_outgoing_edges_with_context(&parsed(graph), &run, "gen", &none, &none)
        };
        let first_lap = [
            SchedulerAction::LoopIterStarted {
                loop_node_id: "fix".into(),
                iter: 1,
                max_iter: 3,
            },
            SchedulerAction::Spawn {
                node_id: "build".into(),
                iter: 1,
            },
        ];
        assert_eq!(entered(""), first_lap);
        // The lap is counted before its first node starts.
        let counted = r#"> loop_iter_started {"loop_node_id": "fix", "iter": 1, "max_iter": 3}"#;
        assert_eq!(entered(counted), first_lap[1..]);
        let lap_2 = r#"> loop_iter_started {"loop_node_id": "fix", "iter": 1, "max_iter": 3}
> node_started build#1
> node_completed build#1
> node_started check#1
> node_completed check#1
> loop_iter_started {"loop_node_id": "fix", "iter": 2, "max_iter": 3}
> node_started build#2
"#;
        assert_eq!(entered(lap_2), []);
        // Closed, it may leave no way to `End`, which is said, but no lap starts.
        let end = r#"> command_issued {"command": "end_region", "region_id": "fix"}"#;
        let started = |action: &SchedulerAction| matches!(action, SchedulerAction::Spawn { .. });
        assert!(!entered(&format!("{lap_2}{end}")).iter().any(started));
    }

    /// Nor does a collection.
    #[test]
    fn a_collection_entered_again_starts_no_lap() {
        let graph = r#"
start -> list
list -> work
work -> end
loop {"id": "fan", "kind": "collection", "members": ["work"], "over": "items"}
"#;
        let items = HashMap::from([("items".to_string(), serde_yaml::from_str("[1, 2]").unwrap())]);
        let entered = |since: &str| {
            let run = journal::run(&format!(
                "> run_started\n> node_started list#1\n> node_completed list#1\n{since}"
            ));
            let none = HashMap::new();
            evaluate_outgoing_edges_with_context(&parsed(graph), &run, "list", &none, &items).len()
        };
        // The collection and its two laps.
        assert_eq!(entered(""), 3);
        let open = r#"> collection_started {"region_id": "fan", "entry": "work", "total_items": 2}
> node_started work#1
> node_started work#2"#;
        assert_eq!(entered(open), 0);
    }

    /// An old switch node sends the Run down the branch it chose.
    #[test]
    fn a_switch_feeds_the_branch_it_chose() {
        let graph = r#"
gen -> sw
sw.again -> fix
sw.default -> ship
node {"id": "gen", "outputs": [{"name": "out", "frontmatter": {"verdict": {"type": "string"}}}]}
node {"id": "sw", "type": "switch", "inputs": [{"name": "in"}], "outputs": [{"name": "again", "when": {"verdict": {"eq": "$BAD"}}}, {"name": "default"}]}
fix -> end
ship -> end
start -> gen
"#;
        let run = journal::run("> run_started\n> node_started gen#1\n> node_completed gen#1");
        for (verdict, chosen) in [("FAIL", "fix"), ("PASS", "ship")] {
            let fields = HashMap::from([("verdict".to_string(), verdict.into())]);
            let vars = HashMap::from([("BAD".to_string(), "FAIL".into())]);
            let actions =
                evaluate_outgoing_edges_with_context(&parsed(graph), &run, "sw", &vars, &fields);
            let started = actions.iter().filter_map(|action| match action {
                SchedulerAction::Spawn { node_id, .. } => Some(node_id.as_str()),
                _ => None,
            });
            assert_eq!(started.collect::<Vec<_>>(), [chosen], "{actions:?}");
        }
    }
}
