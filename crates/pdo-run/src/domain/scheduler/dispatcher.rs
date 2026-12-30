//! The nodes a Run can spawn now, and the ones the session cap holds `waiting`.

use crate::domain::graph_resolver;
use crate::domain::state::NodeStatus;
use crate::domain::state::RunState;
use pdo_pipeline::domain::pipeline::PipelineDef;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadySpawn {
    pub node_id: String,
    pub iter: i64,
}

pub fn compute_ready_to_spawn(pipeline: &PipelineDef, run_state: &RunState) -> Vec<ReadySpawn> {
    graph_resolver::ready_nodes(pipeline, run_state)
        .into_iter()
        .filter(|node_id| match run_state.nodes.get(node_id) {
            None => true,
            Some(n) => n.status.is_settled_complete(),
        })
        .map(|node_id| {
            let iter = reset_member_lap(pipeline, run_state, &node_id)
                .map(|lap| producer_lap(pipeline, run_state, &node_id).unwrap_or(lap))
                .unwrap_or(1);
            ReadySpawn { node_id, iter }
        })
        .collect()
}

/// The lap a member of a bounded loop already entered runs once a Retry reset
/// it: the loop's current lap, the one its producer's routing spawns it at
/// (`forward_spawn_iter`). Lap 1 would race that spawn, and a lap 1 that won
/// would see its back-edge dropped as stale: the Run would stall (a Retry
/// upstream of the loop opens its next lap, CORE-681). `None`: not a reset
/// member of an entered loop, lap 1 as before.
pub(crate) fn reset_member_lap(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
) -> Option<i64> {
    if !run_state.invalidated.contains(node_id) {
        return None;
    }
    let region = crate::domain::loop_region::bounded_region_for_member(pipeline, node_id)?;
    run_state
        .loop_states
        .get(region.id.as_str())
        .map(|ls| ls.current_iter)
}

/// The lap of the member of its loop that feeds `node_id` and settled last, whose
/// routing spawns it (`forward_spawn_iter`). It is behind the loop's lap when a
/// Retry runs again a node the last lap skipped: at the loop's lap, `node_id`
/// would run twice. `None` for the loop's entry, whose lap the loop decides, and
/// for a member no other one feeds.
fn producer_lap(pipeline: &PipelineDef, run_state: &RunState, node_id: &str) -> Option<i64> {
    let region = crate::domain::loop_region::bounded_region_for_member(pipeline, node_id)?;
    if graph_resolver::region_entry(pipeline, &region.members).as_deref() == Some(node_id) {
        return None;
    }
    pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id && e.source.node != node_id)
        .filter(|e| e.when.is_none() && !e.is_else && region.members.contains(&e.source.node))
        .filter_map(|e| run_state.nodes.get(&e.source.node))
        .max_by_key(|producer| (producer.completed_at.as_deref(), producer.iter))
        .map(|producer| producer.iter)
}

/// Drop from `ready` the nodes still held by a bounded loop's guarded exit,
/// read off every completed producer's frontmatter (ADR-0082). The projection
/// alone leaves a window open: a member settled on a FAIL lap whose routing has
/// not appended the next lap yet looks idle, so [`compute_ready_to_spawn`] reads
/// its exit as decided. Its own back-edge says the loop goes on: the node is
/// held, and the loop's routing starts it once the loop exits — PASS,
/// exhaustion, `end_region` or a `force_route` release it
/// ([`super::liveness::bounded_loop_still_iterating`]).
pub fn hold_pending_loop_exits(
    pipeline: &PipelineDef,
    run_state: &RunState,
    ready: Vec<ReadySpawn>,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<ReadySpawn> {
    ready
        .into_iter()
        .filter(|r| {
            !loop_exit_pending_into(pipeline, run_state, &r.node_id, frontmatter_by_node, vars)
        })
        .collect()
}

/// Is a guarded edge into `node_id` fed by a settled bounded-loop member that
/// may still fire it on a later lap ([`super::liveness::loop_exit_pending`])?
/// Feedback edges (the producer downstream of the node) are no precondition.
fn loop_exit_pending_into(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> bool {
    pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id && (e.when.is_some() || e.is_else))
        .map(|e| e.source.node.as_str())
        .filter(|src| *src != node_id && !graph_resolver::reaches(pipeline, node_id, src))
        .filter(|src| {
            run_state
                .nodes
                .get(*src)
                .is_some_and(|n| n.status.is_settled_complete())
        })
        .any(|src| {
            super::liveness::loop_exit_pending(
                pipeline,
                run_state,
                src,
                node_id,
                frontmatter_by_node,
                vars,
            )
        })
}

/// Nodes currently throttled into the `Waiting` state for this run.
///
/// These already exist in the run state (so [`compute_ready_to_spawn`] skips
/// them) but hold no session yet. The dispatcher retries them against the
/// session cap whenever a slot may have freed (admission control, #159).
pub fn waiting_nodes(run_state: &RunState) -> Vec<ReadySpawn> {
    let mut waiting: Vec<ReadySpawn> = run_state
        .nodes
        .values()
        .filter(|n| n.status == NodeStatus::Waiting)
        .map(|n| ReadySpawn {
            node_id: n.node_id.clone(),
            iter: n.iter,
        })
        .collect();
    // Deterministic order so retries are reproducible regardless of HashMap
    // iteration order.
    waiting.sort_by(|a, b| a.node_id.cmp(&b.node_id).then(a.iter.cmp(&b.iter)));
    waiting
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::state::NodeState;
    use pdo_pipeline::domain::pipeline::{
        EdgeDef, EdgeEndpoint, EdgeSource, NodeDef, NodeType, Port, PortType,
    };
    use pretty_assertions::assert_eq;
    use std::collections::HashMap;

    fn make_node(id: &str, inputs: &[&str], outputs: &[&str]) -> NodeDef {
        NodeDef {
            free_live_artifacts: false,
            live_artifacts: Vec::new(),
            skills: Vec::new(),
            isolated_worktree: None,
            id: id.into(),
            name: id.into(),
            node_type: NodeType::Agent,
            inputs: inputs
                .iter()
                .map(|n| Port {
                    name: (*n).into(),
                    port_type: PortType::Markdown,
                    frontmatter: None,
                    when: None,
                    description: None,
                    instructions: None,
                    required: false,
                })
                .collect(),
            outputs: outputs
                .iter()
                .map(|n| Port {
                    name: (*n).into(),
                    port_type: PortType::Markdown,
                    frontmatter: None,
                    when: None,
                    description: None,
                    instructions: None,
                    required: false,
                })
                .collect(),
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
            interface_template: None,
        }
    }

    fn make_edge(src_node: &str, src_port: &str, tgt_node: &str, tgt_port: &str) -> EdgeDef {
        EdgeDef {
            source: EdgeSource::single(src_node, src_port),
            target: EdgeEndpoint {
                node: tgt_node.into(),
                port: tgt_port.into(),
            },
            reason: None,
            when: None,
            is_else: false,
            repeated: false,
            ..Default::default()
        }
    }

    fn empty_run_state() -> RunState {
        RunState::new("run-1".into(), "test".into())
    }

    fn running_node(id: &str) -> NodeState {
        NodeState {
            missing_skills: Vec::new(),
            skipped_skills: Vec::new(),
            declared_env: Vec::new(),
            agent: None,
            skills: None,
            isolated_worktree: None,
            harness: None,
            cost: None,
            node_id: id.into(),
            status: NodeStatus::Running,
            iter: 1,
            started_at: Some("t0".into()),
            completed_at: None,
            failure_reason: None,
            skip_reason: None,
            pruned: false,
            iterations: Vec::new(),
            frontmatter_retries: 0,
            frontmatter_violations: Vec::new(),
            missing_outputs: Vec::new(),
            delivery: None,
            awaiting: None,
            set_aside: false,
        }
    }

    fn waiting_node(id: &str, iter: i64) -> NodeState {
        NodeState {
            missing_skills: Vec::new(),
            skipped_skills: Vec::new(),
            declared_env: Vec::new(),
            agent: None,
            skills: None,
            isolated_worktree: None,
            harness: None,
            cost: None,
            node_id: id.into(),
            status: NodeStatus::Waiting,
            iter,
            started_at: None,
            completed_at: None,
            failure_reason: None,
            skip_reason: None,
            pruned: false,
            iterations: Vec::new(),
            frontmatter_retries: 0,
            frontmatter_violations: Vec::new(),
            missing_outputs: Vec::new(),
            delivery: None,
            awaiting: None,
            set_aside: false,
        }
    }

    #[test]
    fn waiting_nodes_returns_throttled_nodes_in_deterministic_order() {
        let mut state = empty_run_state();
        state.nodes.insert("zed".into(), waiting_node("zed", 2));
        state.nodes.insert("abe".into(), waiting_node("abe", 1));
        state.nodes.insert("runner".into(), running_node("runner"));
        state.nodes.insert("done".into(), completed_node("done"));

        let waiting = waiting_nodes(&state);
        assert_eq!(
            waiting,
            vec![
                ReadySpawn {
                    node_id: "abe".into(),
                    iter: 1,
                },
                ReadySpawn {
                    node_id: "zed".into(),
                    iter: 2,
                },
            ],
            "only Waiting nodes, sorted, with their preserved iter"
        );
    }

    fn completed_node(id: &str) -> NodeState {
        NodeState {
            missing_skills: Vec::new(),
            skipped_skills: Vec::new(),
            declared_env: Vec::new(),
            agent: None,
            skills: None,
            isolated_worktree: None,
            harness: None,
            cost: None,
            node_id: id.into(),
            status: NodeStatus::Completed,
            iter: 1,
            started_at: Some("t0".into()),
            completed_at: Some("t1".into()),
            failure_reason: None,
            skip_reason: None,
            pruned: false,
            iterations: Vec::new(),
            frontmatter_retries: 0,
            frontmatter_violations: Vec::new(),
            missing_outputs: Vec::new(),
            delivery: None,
            awaiting: None,
            set_aside: false,
        }
    }

    #[test]
    fn idempotent_no_double_spawn() {
        let pipeline = PipelineDef {
            name: "linear".into(),
            version: None,
            variables: HashMap::new(),
            nodes: vec![
                make_node("planner", &["task"], &["plan"]),
                make_node("implementer", &["plan"], &["summary"]),
            ],
            edges: vec![make_edge("planner", "plan", "implementer", "plan")],
            loops: Vec::new(),
            notes: Vec::new(),
            prompt_required: true,
            grid_size: None,
            wait_for_started_nodes: false,
        };

        let state = empty_run_state();
        let ready = compute_ready_to_spawn(&pipeline, &state);
        assert_eq!(
            ready,
            vec![ReadySpawn {
                node_id: "planner".into(),
                iter: 1,
            }]
        );

        let mut state = empty_run_state();
        state
            .nodes
            .insert("planner".into(), running_node("planner"));
        let ready = compute_ready_to_spawn(&pipeline, &state);
        assert!(ready.is_empty(), "running node should not be re-spawned");

        let mut state = empty_run_state();
        state
            .nodes
            .insert("planner".into(), completed_node("planner"));
        let ready = compute_ready_to_spawn(&pipeline, &state);
        assert_eq!(
            ready,
            vec![ReadySpawn {
                node_id: "implementer".into(),
                iter: 1,
            }]
        );

        state
            .nodes
            .insert("implementer".into(), running_node("implementer"));
        let ready = compute_ready_to_spawn(&pipeline, &state);
        assert!(ready.is_empty());
    }

    /// `gen` feeds the loop `build`, `check`, whose FAIL re-enters `build`.
    const RELAP: &str = r#"
name: relap
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gen, name: gen, type: agent, outputs: [{ name: spec }] }
  - { id: build, name: build, type: agent, outputs: [{ name: code }] }
  - { id: check, name: check, type: agent, outputs: [{ name: review }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: gen, port: task }
  - source: { node: gen, port: spec }
    target: { node: build, port: spec }
  - source: { node: build, port: code }
    target: { node: check, port: code }
  - source: { node: check, port: review }
    target: { node: build, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: check, port: review }
    target: { node: end, port: result }
    when: { verdict: { eq: PASS } }
loops:
  - { id: build_loop, kind: bounded, members: [build, check], max_iter: 3 }
"#;

    /// CORE-681: a Retry of `gen` reset the loop's members and opened its lap 4.
    /// The readiness sweep runs a reset member at that lap, the one its
    /// producer's routing spawns it at: a lap 1 racing it would see its FAIL
    /// dropped as stale, and the Run would stall.
    #[test]
    fn a_member_a_retry_reset_is_ready_at_the_loops_lap() {
        use super::super::convergence_tests::{node, DONE};
        let pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(RELAP)
            .unwrap()
            .pipeline;
        let mut state = empty_run_state();
        state.loop_states.insert(
            "build_loop".into(),
            crate::domain::state::LoopState {
                loop_node_id: "build_loop".into(),
                current_iter: 4,
                max_iter: 6,
                break_received: false,
                done: false,
            },
        );
        state.invalidated.insert("check".into());
        state.nodes.insert("gen".into(), node("gen", &[(2, DONE)]));
        state
            .nodes
            .insert("build".into(), node("build", &[(4, DONE)]));

        assert_eq!(
            compute_ready_to_spawn(&pipeline, &state),
            vec![ReadySpawn {
                node_id: "check".into(),
                iter: 4
            }]
        );

        // Never reset: lap 1, as before (a loop entered for the first time).
        state.invalidated.clear();
        assert_eq!(compute_ready_to_spawn(&pipeline, &state)[0].iter, 1);
    }

    /// Lap 2 skipped `build` and `after`; a Retry runs `build` again on lap 1,
    /// its own. The sweep runs `after` on that lap, as the routing of `build`
    /// does: on the loop's lap 2, `after` would run twice. `check`, fed by
    /// `pick` on lap 2 as well, follows `after`, which ended last.
    #[test]
    fn a_member_reset_behind_the_loop_is_ready_at_the_lap_of_its_producer() {
        use super::super::convergence_tests::{node, DONE};
        let pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(
            r#"
name: behind
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: pick, name: pick, type: agent, outputs: [{ name: out }] }
  - { id: build, name: build, type: agent, outputs: [{ name: out }] }
  - { id: after, name: after, type: agent, outputs: [{ name: out }] }
  - { id: check, name: check, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: pick, port: task } }
  - { source: { node: pick, port: out }, target: { node: build, port: in }, when: { verdict: { eq: PASS } } }
  - { source: { node: pick, port: out }, target: { node: check, port: pick } }
  - { source: { node: build, port: out }, target: { node: after, port: in } }
  - { source: { node: after, port: out }, target: { node: check, port: after } }
  - { source: { node: check, port: out }, target: { node: pick, port: back }, when: { verdict: { eq: FAIL } } }
  - { source: { node: check, port: out }, target: { node: end, port: result }, when: { verdict: { eq: PASS } } }
loops:
  - { id: lp, kind: bounded, members: [pick, build, after, check], max_iter: 3 }
"#,
        )
        .unwrap()
        .pipeline;
        let ended = |id: &str, laps: &[(i64, NodeStatus)], at: &str| {
            let mut ended = node(id, laps);
            ended.completed_at = Some(at.into());
            ended
        };
        let mut state = empty_run_state();
        state.loop_states.insert(
            "lp".into(),
            crate::domain::state::LoopState {
                loop_node_id: "lp".into(),
                current_iter: 2,
                max_iter: 3,
                break_received: false,
                done: false,
            },
        );
        state.invalidated.insert("after".into());
        state.invalidated.insert("check".into());
        let pick = ended("pick", &[(1, DONE), (2, DONE)], "2026-12-30T12:00:01.000Z");
        state.nodes.insert("pick".into(), pick);
        let build = ended("build", &[(1, DONE)], "2026-12-30T12:00:02.000Z");
        state.nodes.insert("build".into(), build);
        let ready = |node_id: &str| {
            vec![ReadySpawn {
                node_id: node_id.into(),
                iter: 1,
            }]
        };
        assert_eq!(compute_ready_to_spawn(&pipeline, &state), ready("after"));

        let after = ended("after", &[(1, DONE)], "2026-12-30T12:00:03.000Z");
        state.nodes.insert("after".into(), after);
        assert_eq!(compute_ready_to_spawn(&pipeline, &state), ready("check"));
    }
}
