//! Canonical input resolution (#194 / #210 / #353 / #370).
//!
//! THE single rule deciding which upstream iteration a consumer NodeRun reads
//! its inputs from: **the latest iteration of the source node that
//! Completed**. Artifacts written by failed iterations stay on disk (forensic
//! value) but are never resolvable as inputs; a feeder that only ever ran at
//! iter 1 keeps serving its iter-1 artifact to consumers at any lap — it is
//! never dragged into a loop lap (#195/#199).
//!
//! [`resolve_consumer_inputs`] is the single edge-walk that turns a consumer's
//! incoming edges into concrete Blackboard paths, with that iteration decision
//! baked in. Every production resolution path projects over it — none walks the
//! edges itself (#370):
//! - `prompt_augmenter::resolve_input_paths` (spawn-time preamble + script env),
//! - `node_primitives::resolve_inputs` (manual `start_node` forensic payload),
//! - `node_io_resolver::resolve` (the inspector `/io` endpoint + `node_done`).
//!
//! This is a pure module: it takes the pre-resolved iteration maps (built by
//! [`resolved_source_iters`] / [`resolved_repeated_iters`] from a `RunState`)
//! rather than a `RunState` itself, so `prompt_augmenter` — which is pure and
//! cannot hold a `RunState` — shares the exact same walk. Callers holding a
//! `RunState` build the two maps first.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::domain::state::RunState;
use pdo_pipeline::domain::pipeline::{EdgeDef, PipelineDef};

/// The iteration of `source_node_id` whose artifacts a consumer should read.
///
/// Picks the highest iteration recorded as `Completed` for the source —
/// skipping failed/stopped iterations, whose artifacts are quarantined from
/// resolution. Falls back to the source's head `iter` when its head status is
/// `Completed` but no per-iteration history exists (legacy states), and to
/// `consumer_iter` when the source has no completed iteration at all (the
/// path then points where the artifact will appear, preserving the previous
/// positional behavior for overrides/injection flows).
pub fn source_iter(run_state: &RunState, source_node_id: &str, consumer_iter: i64) -> i64 {
    run_state
        .latest_completed_iter(source_node_id)
        .unwrap_or(consumer_iter)
}

/// Resolves, for one consumer node, the source iteration of every incoming
/// edge: a map `source node id -> iter to read`. One entry per distinct
/// source feeding `node_id`.
pub fn resolved_source_iters(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
    consumer_iter: i64,
) -> HashMap<String, i64> {
    pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id)
        .map(|e| {
            (
                e.source.node.clone(),
                source_iter(run_state, &e.source.node, consumer_iter),
            )
        })
        .collect()
}

/// Why an upstream node has nothing for its consumer to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Absence {
    /// It has no completed iteration yet: the consumer was launched ahead of it
    /// (an on-demand node, ADR-0086, a force-started node).
    NotYet,
    /// It was pruned: its branch was not taken, so it never ran and fires
    /// nothing. A convergence consumes only the branches that fired (ADR-0082).
    NotTaken,
}

/// The upstream nodes feeding `node_id` that delivered nothing to read, and
/// why. `Start` is never absent (it is the Run's prompt).
pub fn absent_sources(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
) -> HashMap<String, Absence> {
    pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id)
        .map(|e| e.source.node.as_str())
        .filter(|src| {
            !pipeline.nodes.iter().any(|n| {
                n.id == *src && n.node_type == pdo_pipeline::domain::pipeline::NodeType::Start
            })
        })
        .filter_map(|src| {
            let absence = if run_state.is_pruned(src) {
                Absence::NotTaken
            } else if run_state.latest_completed_iter(src).is_none() {
                Absence::NotYet
            } else {
                return None;
            };
            Some((src.to_string(), absence))
        })
        .collect()
}

/// Does `edge` hand its consumer **every** completed lap of its source, rather
/// than the latest one? A `repeated` edge does (#353), and so does the exit of
/// a `kind: collection` region (member → non-member, ADR-0082): the node
/// downstream of the region converges on every lap, one artifact per item, in
/// item order (lap `n` works item `n`).
pub fn pools_every_lap(pipeline: &PipelineDef, edge: &EdgeDef) -> bool {
    edge.repeated
        || crate::domain::loop_region::collection_region_for_member(pipeline, &edge.source.node)
            .is_some_and(|region| !region.members.contains(&edge.target.node))
}

/// For one consumer node, the set of completed source iterations of every
/// pooled incoming edge ([`pools_every_lap`]): `source node id -> completed
/// iters (asc)` (#353).
///
/// The set-valued twin of [`resolved_source_iters`], for `repeated`/pooled
/// inputs that accumulate one artifact per completed source lap. Only
/// `repeated` edges are included (non-repeated inputs resolve via
/// [`resolved_source_iters`]). Keyed by source node id, consistent with that
/// map. Delegates to [`RunState::completed_iters`] — the single authority; the
/// disk is never scanned for iterations, only read at the blessed ones. A
/// source with no completed iteration maps to an empty `Vec` (the pool is
/// empty — never a raw `iter-*` glob, which cannot exclude a failed iter).
pub fn resolved_repeated_iters(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
) -> HashMap<String, Vec<i64>> {
    pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id && pools_every_lap(pipeline, e))
        .map(|e| {
            let mut iters = run_state.completed_iters(&e.source.node);
            iters.sort_unstable();
            iters.dedup();
            (e.source.node.clone(), iters)
        })
        .collect()
}

/// One consumer input, fully resolved to concrete Blackboard path(s).
///
/// The neutral shape all three consumers project over (#370): the inspector
/// adds `FileInfo`/frontmatter + a disk stat, the preamble adds prose and reads
/// `from_start`, the forensic payload flattens `paths` to a `\n`-joined string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedInput {
    /// The consumer-side (target) port this input feeds.
    pub port: String,
    /// The upstream node the input comes from.
    pub source_node: String,
    /// True when the source is the Start node — the input is the run's user
    /// prompt (`_input/output.md`), not a per-iteration artifact.
    pub from_start: bool,
    /// True when the edge accumulates across iterations (#149 / #353), or is
    /// the exit of a collection region (every lap, [`pools_every_lap`]).
    pub repeated: bool,
    /// True when the source port is a `files` output: each path is then the
    /// port folder, with every file the source dropped in it, not an
    /// `output.md`.
    pub folder: bool,
    /// The concrete resolved path(s): exactly one for a single wire or a
    /// Start-sourced prompt; one per COMPLETED source iteration for a
    /// `repeated`/pooled input (empty when the source has completed none —
    /// never a raw `iter-*` glob).
    pub paths: Vec<PathBuf>,
}

/// THE single edge-walk turning a consumer's incoming edges into concrete input
/// paths, with the iteration decision delegated to [`source_iter`] /
/// completed-iters (#194 / #210 / #353). One [`ResolvedInput`] per CARRIED PORT
/// of each incoming edge — one per edge for the single-port form every pre-#843
/// pipeline uses, one per port for a multi-port edge (ADR-0073: one edge, one
/// firing, one emergent input per carried port) — in edge-declaration then
/// port-declaration order; pooling of same-named inputs is a projection concern
/// left to each consumer.
///
/// Pure: it consumes the pre-resolved iteration maps — `source_iters` from
/// [`resolved_source_iters`] (covers every incoming edge) and `repeated_iters`
/// from [`resolved_repeated_iters`] (repeated edges only). A non-repeated source
/// absent from `source_iters` falls back to `consumer_iter` (positional), the
/// same fallback [`source_iter`] applies for override/injection flows; a
/// repeated source absent from `repeated_iters` pools nothing.
pub fn resolve_consumer_inputs(
    pipeline: &PipelineDef,
    artifacts_dir: &Path,
    node_id: &str,
    consumer_iter: i64,
    source_iters: &HashMap<String, i64>,
    repeated_iters: &HashMap<String, Vec<i64>>,
) -> Vec<ResolvedInput> {
    pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id)
        .flat_map(|edge| {
            let source_node = &edge.source.node;
            // A Start-sourced edge reads the run's user prompt (`_input`), never
            // a per-iteration artifact — the canonical rule `prompt_augmenter`
            // has always applied; unified here so every consumer agrees (#370).
            let from_start = pipeline.nodes.iter().any(|n| {
                n.id == *source_node
                    && n.node_type == pdo_pipeline::domain::pipeline::NodeType::Start
            });

            let repeated = pools_every_lap(pipeline, edge);
            edge.emergent_inputs()
                .into_iter()
                .map(|(source_port, input_name)| {
                    let folder = !from_start && is_files_port(pipeline, source_node, &source_port);
                    let consumed = |n: i64| {
                        if folder {
                            crate::domain::blackboard::port_dir(
                                artifacts_dir,
                                source_node,
                                n,
                                &source_port,
                            )
                        } else {
                            crate::domain::blackboard::artifact_path(
                                artifacts_dir,
                                source_node,
                                n,
                                &source_port,
                            )
                        }
                    };
                    let paths = if from_start {
                        vec![crate::domain::blackboard::input_path(artifacts_dir)]
                    } else if repeated {
                        // #353: one concrete path per COMPLETED source iteration.
                        repeated_iters
                            .get(source_node.as_str())
                            .map(|iters| iters.iter().map(|&n| consumed(n)).collect())
                            .unwrap_or_default()
                    } else {
                        // #194 / #370: the source's latest COMPLETED iteration, never
                        // the consumer's positional `iter` (which a cross-iteration or
                        // external feeder never produced).
                        let it = source_iters
                            .get(source_node.as_str())
                            .copied()
                            .unwrap_or(consumer_iter);
                        vec![consumed(it)]
                    };

                    ResolvedInput {
                        port: input_name,
                        source_node: source_node.clone(),
                        from_start,
                        repeated,
                        folder,
                        paths,
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether `node_id` declares `port` as a `files` output: its consumers then
/// read the port folder.
fn is_files_port(pipeline: &PipelineDef, node_id: &str, port: &str) -> bool {
    pipeline
        .nodes
        .iter()
        .find(|n| n.id == node_id)
        .and_then(|n| n.outputs.iter().find(|p| p.name == port))
        .is_some_and(|p| p.port_type == pdo_pipeline::domain::pipeline::PortType::Files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::state::{IterationInfo, NodeState, NodeStatus};

    fn node_with_iterations(id: &str, iters: &[(i64, NodeStatus)]) -> NodeState {
        let (head_iter, head_status) = iters.last().cloned().unwrap_or((1, NodeStatus::Pending));
        NodeState {
            missing_skills: Vec::new(),
            skipped_skills: Vec::new(),
            declared_env: Vec::new(),
            agent: None,
            skills: None,
            isolated_worktree: None,
            harness: None,
            cost: None,
            node_id: id.to_string(),
            status: head_status,
            iter: head_iter,
            started_at: None,
            completed_at: None,
            failure_reason: None,
            skip_reason: None,
            pruned: false,
            iterations: iters
                .iter()
                .map(|(iter, status)| IterationInfo {
                    iter: *iter,
                    status: status.clone(),
                    started_at: None,
                    completed_at: None,
                    interactive: false,
                    completion_released: false,
                    waited_ms: 0,
                    open_wait_since: None,
                })
                .collect(),
            frontmatter_retries: 0,
            frontmatter_violations: Vec::new(),
            missing_outputs: Vec::new(),
            delivery: None,
            awaiting: None,
            set_aside: false,
        }
    }

    fn state_with(nodes: Vec<NodeState>) -> RunState {
        let mut s = RunState::new("run-1".into(), "test".into());
        for n in nodes {
            s.nodes.insert(n.node_id.clone(), n);
        }
        s
    }

    #[test]
    fn failed_iteration_artifacts_are_excluded_from_resolution() {
        // Forensic run 9c8d123: the griller wrote plan/ at iter 1 then FAILED,
        // and completed at iter 2. The implementer must read iter-2, never the
        // failed iter-1 plan.
        let state = state_with(vec![node_with_iterations(
            "griller",
            &[(1, NodeStatus::Failed), (2, NodeStatus::Completed)],
        )]);
        assert_eq!(source_iter(&state, "griller", 1), 2);
    }

    #[test]
    fn external_feeder_keeps_serving_its_completed_iter_at_any_lap() {
        // A feeder outside the loop region completed once at iter 1. A member
        // consumer at lap 3 still reads the feeder's iter-1 artifact — the
        // feeder is never expected to have produced an iter-3 input (#195).
        let state = state_with(vec![node_with_iterations(
            "feeder",
            &[(1, NodeStatus::Completed)],
        )]);
        assert_eq!(source_iter(&state, "feeder", 3), 1);
    }

    #[test]
    fn consumer_and_producer_align_on_the_lap_in_nominal_flow() {
        // Inside a region, the producer completes lap 2 right before the
        // consumer spawns at lap 2: latest-completed resolution gives the
        // positional alignment the nominal flow always had.
        let state = state_with(vec![node_with_iterations(
            "impl",
            &[(1, NodeStatus::Completed), (2, NodeStatus::Completed)],
        )]);
        assert_eq!(source_iter(&state, "impl", 2), 2);
    }

    #[test]
    fn source_without_any_completed_iteration_falls_back_to_consumer_iter() {
        // Override/injection flows: the path points where the artifact will
        // appear (positional), since nothing has completed yet.
        let state = state_with(vec![node_with_iterations(
            "up",
            &[(1, NodeStatus::Running)],
        )]);
        assert_eq!(source_iter(&state, "up", 1), 1);
        assert_eq!(source_iter(&state, "absent", 2), 2);
    }

    #[test]
    fn resolved_source_iters_maps_every_incoming_edge_join() {
        // Loop-entry join (#194): griller completed iter 2 (after a failed
        // iter 1), implementer completed iter 1. The join consumer resolves
        // each source independently — no positional iter alignment, no stall.
        use pdo_pipeline::domain::pipeline::{EdgeDef, EdgeEndpoint, EdgeSource, PipelineDef};
        let pipeline = PipelineDef {
            name: "join".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![],
            edges: vec![
                EdgeDef {
                    source: EdgeSource::single("griller", "agentic_test"),
                    target: EdgeEndpoint {
                        node: "tester".into(),
                        port: "test".into(),
                    },
                    ..Default::default()
                },
                EdgeDef {
                    source: EdgeSource::single("impl", "out"),
                    target: EdgeEndpoint {
                        node: "tester".into(),
                        port: "code".into(),
                    },
                    ..Default::default()
                },
            ],
            loops: vec![],
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };
        let state = state_with(vec![
            node_with_iterations(
                "griller",
                &[(1, NodeStatus::Failed), (2, NodeStatus::Completed)],
            ),
            node_with_iterations("impl", &[(1, NodeStatus::Completed)]),
        ]);
        let resolved = resolved_source_iters(&pipeline, &state, "tester", 1);
        assert_eq!(resolved.get("griller"), Some(&2));
        assert_eq!(resolved.get("impl"), Some(&1));
    }

    #[test]
    fn resolved_repeated_iters_pools_only_completed_source_iters() {
        // #353: a `repeated` edge reviewer→impl. The reviewer failed iter 2, so
        // the pool is {1, 3} — the failed iter is quarantined, never globbed in.
        // A second, non-repeated edge is ignored (it resolves via source_iter).
        use pdo_pipeline::domain::pipeline::{EdgeDef, EdgeEndpoint, EdgeSource, PipelineDef};
        let pipeline = PipelineDef {
            name: "cycle".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![],
            edges: vec![
                EdgeDef {
                    source: EdgeSource::single("reviewer", "review"),
                    target: EdgeEndpoint {
                        node: "impl".into(),
                        port: "reviews".into(),
                    },
                    repeated: true,
                    ..Default::default()
                },
                EdgeDef {
                    source: EdgeSource::single("planner", "plan"),
                    target: EdgeEndpoint {
                        node: "impl".into(),
                        port: "plan".into(),
                    },
                    repeated: false,
                    ..Default::default()
                },
            ],
            loops: vec![],
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };
        let state = state_with(vec![
            node_with_iterations(
                "reviewer",
                &[
                    (1, NodeStatus::Completed),
                    (2, NodeStatus::Failed),
                    (3, NodeStatus::Completed),
                ],
            ),
            node_with_iterations("planner", &[(1, NodeStatus::Completed)]),
        ]);
        let resolved = resolved_repeated_iters(&pipeline, &state, "impl");
        assert_eq!(resolved.get("reviewer"), Some(&vec![1, 3]));
        assert_eq!(
            resolved.get("planner"),
            None,
            "non-repeated edges are excluded — they resolve via resolved_source_iters"
        );
    }

    #[test]
    fn resolved_repeated_iters_empty_pool_when_source_has_no_completed_iter() {
        // #353 D6: a repeated source that has not completed any iteration yet
        // maps to an empty Vec — the pool is empty, not a raw glob.
        use pdo_pipeline::domain::pipeline::{EdgeDef, EdgeEndpoint, EdgeSource, PipelineDef};
        let pipeline = PipelineDef {
            name: "cycle".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![],
            edges: vec![EdgeDef {
                source: EdgeSource::single("reviewer", "review"),
                target: EdgeEndpoint {
                    node: "impl".into(),
                    port: "reviews".into(),
                },
                repeated: true,
                ..Default::default()
            }],
            loops: vec![],
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };
        let state = state_with(vec![node_with_iterations(
            "reviewer",
            &[(1, NodeStatus::Running)],
        )]);
        let resolved = resolved_repeated_iters(&pipeline, &state, "impl");
        assert_eq!(resolved.get("reviewer"), Some(&Vec::<i64>::new()));
    }

    // Asserting the iteration decision on this seam asserts it for all three
    // consumers (node_io_resolver, prompt_augmenter, node_primitives).

    use std::path::{Path, PathBuf};

    fn node_def(
        id: &str,
        node_type: pdo_pipeline::domain::pipeline::NodeType,
    ) -> pdo_pipeline::domain::pipeline::NodeDef {
        pdo_pipeline::domain::pipeline::NodeDef {
            free_live_artifacts: false,
            live_artifacts: Vec::new(),
            skills: Vec::new(),
            isolated_worktree: None,
            id: id.into(),
            name: id.into(),
            node_type,
            inputs: vec![],
            outputs: vec![],
            interactive: false,
            view: None,
            max_iter: None,
            over: None,
            pin_harness: None,
            harnesses: Default::default(),
            agent_choice: None,
            auto_fail: None,
            orchestrator: false,
            on_demand: false,
        }
    }

    fn wire_pipeline(
        repeated: bool,
        source_type: pdo_pipeline::domain::pipeline::NodeType,
    ) -> PipelineDef {
        use pdo_pipeline::domain::pipeline::{EdgeDef, EdgeEndpoint, EdgeSource};
        PipelineDef {
            name: "wire".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![
                node_def("planner", source_type),
                node_def(
                    "implementer",
                    pdo_pipeline::domain::pipeline::NodeType::Agent,
                ),
            ],
            edges: vec![EdgeDef {
                source: EdgeSource::single("planner", "plan"),
                target: EdgeEndpoint {
                    node: "implementer".into(),
                    port: "plan".into(),
                },
                repeated,
                ..Default::default()
            }],
            loops: vec![],
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        }
    }

    /// Build the two iteration maps the way every RunState-holding consumer does,
    /// then run the shared seam — exercising the exact production path.
    fn resolve_over_seam(
        pipeline: &PipelineDef,
        state: &RunState,
        artifacts: &Path,
        node_id: &str,
        consumer_iter: i64,
    ) -> Vec<ResolvedInput> {
        let source_iters = resolved_source_iters(pipeline, state, node_id, consumer_iter);
        let repeated_iters = resolved_repeated_iters(pipeline, state, node_id);
        resolve_consumer_inputs(
            pipeline,
            artifacts,
            node_id,
            consumer_iter,
            &source_iters,
            &repeated_iters,
        )
    }

    #[test]
    fn resolve_consumer_inputs_single_wire_reads_latest_completed_source() {
        // #370 core guard (RED→GREEN): a non-repeated edge whose source FAILED at
        // iter-1 then COMPLETED at iter-2 resolves to iter-2 — the source's
        // latest-completed iter — no matter the consumer's own iter. This is the
        // one decision node_io_resolver used to get wrong (it read the consumer's
        // iter positionally); all three consumers now inherit this assertion.
        let pipeline = wire_pipeline(false, pdo_pipeline::domain::pipeline::NodeType::Agent);
        let state = state_with(vec![node_with_iterations(
            "planner",
            &[(1, NodeStatus::Failed), (2, NodeStatus::Completed)],
        )]);
        let artifacts = Path::new("/artifacts");

        // The consumer reads at lap 1 AND at lap 3 — both resolve to iter-2.
        for consumer_iter in [1, 3] {
            let resolved =
                resolve_over_seam(&pipeline, &state, artifacts, "implementer", consumer_iter);
            assert_eq!(resolved.len(), 1);
            assert_eq!(resolved[0].port, "plan");
            assert!(!resolved[0].repeated);
            assert!(!resolved[0].from_start);
            assert_eq!(
                resolved[0].paths,
                vec![PathBuf::from("/artifacts/planner/iter-2/plan/output.md")],
                "resolves to the source's latest-completed iter, not consumer_iter={consumer_iter}"
            );
        }
    }

    fn with_files_output(mut pipeline: PipelineDef) -> PipelineDef {
        pipeline.nodes[0].outputs = vec![pdo_pipeline::domain::pipeline::Port {
            name: "plan".into(),
            port_type: pdo_pipeline::domain::pipeline::PortType::Files,
            frontmatter: None,
            when: None,
            description: None,
            instructions: None,
            required: false,
        }];
        pipeline
    }

    #[test]
    fn a_files_output_resolves_to_its_port_folder() {
        let pipeline = with_files_output(wire_pipeline(
            false,
            pdo_pipeline::domain::pipeline::NodeType::Agent,
        ));
        let state = state_with(vec![node_with_iterations(
            "planner",
            &[(1, NodeStatus::Completed)],
        )]);
        let resolved =
            resolve_over_seam(&pipeline, &state, Path::new("/artifacts"), "implementer", 1);
        assert!(resolved[0].folder);
        assert_eq!(
            resolved[0].paths,
            vec![PathBuf::from("/artifacts/planner/iter-1/plan")]
        );
    }

    #[test]
    fn a_repeated_files_output_pools_one_folder_per_completed_iter() {
        let pipeline = with_files_output(wire_pipeline(
            true,
            pdo_pipeline::domain::pipeline::NodeType::Agent,
        ));
        let state = state_with(vec![node_with_iterations(
            "planner",
            &[(1, NodeStatus::Completed), (2, NodeStatus::Completed)],
        )]);
        let resolved =
            resolve_over_seam(&pipeline, &state, Path::new("/artifacts"), "implementer", 3);
        assert_eq!(
            resolved[0].paths,
            vec![
                PathBuf::from("/artifacts/planner/iter-1/plan"),
                PathBuf::from("/artifacts/planner/iter-2/plan"),
            ]
        );
    }

    #[test]
    fn a_markdown_output_is_no_folder() {
        let pipeline = wire_pipeline(false, pdo_pipeline::domain::pipeline::NodeType::Agent);
        let state = state_with(vec![node_with_iterations(
            "planner",
            &[(1, NodeStatus::Completed)],
        )]);
        let resolved =
            resolve_over_seam(&pipeline, &state, Path::new("/artifacts"), "implementer", 1);
        assert!(!resolved[0].folder);
    }

    #[test]
    fn resolve_consumer_inputs_repeated_pools_only_completed_iters() {
        // #353 within the unified seam: a repeated edge enumerates one concrete
        // path per COMPLETED source iter (iter-2 failed → quarantined), ascending.
        let pipeline = wire_pipeline(true, pdo_pipeline::domain::pipeline::NodeType::Agent);
        let state = state_with(vec![node_with_iterations(
            "planner",
            &[
                (1, NodeStatus::Completed),
                (2, NodeStatus::Failed),
                (3, NodeStatus::Completed),
            ],
        )]);
        let resolved =
            resolve_over_seam(&pipeline, &state, Path::new("/artifacts"), "implementer", 4);
        assert_eq!(resolved.len(), 1);
        assert!(resolved[0].repeated);
        assert_eq!(
            resolved[0].paths,
            vec![
                PathBuf::from("/artifacts/planner/iter-1/plan/output.md"),
                PathBuf::from("/artifacts/planner/iter-3/plan/output.md"),
            ]
        );
    }

    #[test]
    fn resolve_consumer_inputs_start_source_reads_the_run_prompt() {
        // A Start-sourced edge resolves to the run's `_input/output.md`, never a
        // per-iteration artifact — unified from prompt_augmenter so node_io and
        // node_primitives agree (#370).
        let pipeline = wire_pipeline(false, pdo_pipeline::domain::pipeline::NodeType::Start);
        let state = state_with(vec![node_with_iterations(
            "planner",
            &[(1, NodeStatus::Completed)],
        )]);
        let resolved =
            resolve_over_seam(&pipeline, &state, Path::new("/artifacts"), "implementer", 1);
        assert_eq!(resolved.len(), 1);
        assert!(resolved[0].from_start);
        assert_eq!(
            resolved[0].paths,
            vec![PathBuf::from("/artifacts/_input/output.md")]
        );
    }

    #[test]
    fn resolve_consumer_inputs_falls_back_to_consumer_iter_when_source_unstarted() {
        // Override/injection flows: nothing completed → the path points where the
        // artifact will appear (positional consumer_iter), preserving prior
        // behaviour for start_node-ahead-of-deps.
        let pipeline = wire_pipeline(false, pdo_pipeline::domain::pipeline::NodeType::Agent);
        let state = state_with(vec![node_with_iterations(
            "planner",
            &[(1, NodeStatus::Running)],
        )]);
        let resolved =
            resolve_over_seam(&pipeline, &state, Path::new("/artifacts"), "implementer", 2);
        assert_eq!(
            resolved[0].paths,
            vec![PathBuf::from("/artifacts/planner/iter-2/plan/output.md")]
        );
    }

    // ── Multi-output edges (ADR-0073 / #843) ────────────────────────────────

    fn multi_port_wire_pipeline() -> PipelineDef {
        use pdo_pipeline::domain::pipeline::{EdgeDef, EdgeEndpoint, EdgeSource};
        PipelineDef {
            name: "wire-multi".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![
                node_def("planner", pdo_pipeline::domain::pipeline::NodeType::Agent),
                node_def(
                    "implementer",
                    pdo_pipeline::domain::pipeline::NodeType::Agent,
                ),
            ],
            edges: vec![EdgeDef {
                source: EdgeSource {
                    node: "planner".into(),
                    ports: vec!["plan".into(), "spec".into()],
                },
                target: EdgeEndpoint {
                    node: "implementer".into(),
                    port: "plan".into(),
                },
                ..Default::default()
            }],
            loops: vec![],
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        }
    }

    #[test]
    fn a_multi_port_edge_resolves_one_input_per_carried_port() {
        // ADR-0073: one edge, one firing, one emergent input per carried port —
        // each named after its own output and reading its own artifact.
        let pipeline = multi_port_wire_pipeline();
        let state = state_with(vec![node_with_iterations(
            "planner",
            &[(1, NodeStatus::Completed)],
        )]);
        let resolved =
            resolve_over_seam(&pipeline, &state, Path::new("/artifacts"), "implementer", 1);

        assert_eq!(resolved.len(), 2);
        assert_eq!(resolved[0].port, "plan");
        assert_eq!(
            resolved[0].paths,
            vec![PathBuf::from("/artifacts/planner/iter-1/plan/output.md")]
        );
        assert_eq!(resolved[1].port, "spec");
        assert_eq!(
            resolved[1].paths,
            vec![PathBuf::from("/artifacts/planner/iter-1/spec/output.md")]
        );
    }

    #[test]
    fn a_single_port_edge_still_resolves_exactly_one_input() {
        // Backward compatibility: the pre-#843 shape keeps the target's declared
        // input name, whatever the source port is called.
        let pipeline = wire_pipeline(false, pdo_pipeline::domain::pipeline::NodeType::Agent);
        let state = state_with(vec![node_with_iterations(
            "planner",
            &[(1, NodeStatus::Completed)],
        )]);
        let resolved =
            resolve_over_seam(&pipeline, &state, Path::new("/artifacts"), "implementer", 1);
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].port, "plan");
    }

    #[test]
    fn a_repeated_multi_port_edge_pools_each_port_separately() {
        let mut pipeline = multi_port_wire_pipeline();
        pipeline.edges[0].repeated = true;
        let state = state_with(vec![node_with_iterations(
            "planner",
            &[
                (1, NodeStatus::Completed),
                (2, NodeStatus::Failed),
                (3, NodeStatus::Completed),
            ],
        )]);
        let resolved =
            resolve_over_seam(&pipeline, &state, Path::new("/artifacts"), "implementer", 4);

        assert_eq!(resolved.len(), 2);
        assert_eq!(
            resolved[0].paths,
            vec![
                PathBuf::from("/artifacts/planner/iter-1/plan/output.md"),
                PathBuf::from("/artifacts/planner/iter-3/plan/output.md"),
            ]
        );
        assert_eq!(
            resolved[1].paths,
            vec![
                PathBuf::from("/artifacts/planner/iter-1/spec/output.md"),
                PathBuf::from("/artifacts/planner/iter-3/spec/output.md"),
            ]
        );
    }

    #[test]
    fn a_collection_exit_pools_every_lap_in_item_order() {
        // CORE-240 F2-2: the preamble and the script env read this walk too.
        let pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(
            r#"
name: fanout
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: itemizer, name: itemizer, type: agent, outputs: [{ name: item_note }] }
  - { id: summarizer, name: summarizer, type: agent, outputs: [{ name: summary }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: itemizer, port: task }
  - source: { node: itemizer, port: item_note }
    target: { node: summarizer, port: notes }
  - source: { node: summarizer, port: summary }
    target: { node: end, port: result }
loops:
  - { id: fan, kind: collection, over: topics, members: [itemizer] }
"#,
        )
        .unwrap()
        .pipeline;
        let state = state_with(vec![node_with_iterations(
            "itemizer",
            &[
                (3, NodeStatus::Completed),
                (1, NodeStatus::Completed),
                (2, NodeStatus::Completed),
            ],
        )]);
        let resolved =
            resolve_over_seam(&pipeline, &state, Path::new("/artifacts"), "summarizer", 1);

        assert_eq!(resolved.len(), 1);
        assert!(resolved[0].repeated);
        assert_eq!(
            resolved[0].paths,
            (1..=3)
                .map(|n| PathBuf::from(format!("/artifacts/itemizer/iter-{n}/item_note/output.md")))
                .collect::<Vec<_>>()
        );
    }
}
