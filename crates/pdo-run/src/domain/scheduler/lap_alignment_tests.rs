//! A member that runs on some laps only runs the region's lap (#1072): its
//! back-edge then re-enters the region instead of being dropped as stale.

use super::convergence_tests::{node, DONE};
use super::*;
use crate::domain::state::{LoopState, NodeStatus, RunState};

/// The pipeline of #1072: `B` loops back to `A` on NO-GO, `C` (a human gate)
/// runs only after a GO and loops back to `A` unless validated.
const LATE_GATE_LOOP: &str = r#"
name: late-gate-loop
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: a, name: A, type: agent, outputs: [{ name: out }] }
  - { id: b, name: B, type: agent, outputs: [{ name: out }] }
  - { id: c, name: C, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: a, port: in }
  - source: { node: a, port: out }
    target: { node: b, port: in }
  - source: { node: b, port: out }
    target: { node: c, port: in }
    when: { Verdict: { eq: GO } }
  - source: { node: b, port: out }
    target: { node: a, port: in }
    else: true
  - source: { node: c, port: out }
    target: { node: end, port: result }
    when: { Status: { eq: Validated } }
  - source: { node: c, port: out }
    target: { node: a, port: in }
    else: true
loops:
  - { id: r, kind: bounded, members: [a, b, c], max_iter: 5 }
"#;

fn pipeline() -> PipelineDef {
    pdo_pipeline::domain::pipeline::parse_pipeline(LATE_GATE_LOOP)
        .unwrap()
        .pipeline
}

fn at_lap(iter: i64) -> LoopState {
    LoopState {
        loop_node_id: "r".into(),
        current_iter: iter,
        max_iter: 5,
        break_received: false,
        done: false,
    }
}

fn fields(key: &str, value: &str) -> HashMap<String, serde_yaml::Value> {
    HashMap::from([(key.to_string(), serde_yaml::Value::String(value.into()))])
}

fn laps(n: i64) -> Vec<(i64, NodeStatus)> {
    (1..=n).map(|i| (i, DONE)).collect()
}

#[test]
fn a_gate_reached_first_on_lap_2_runs_lap_2() {
    let mut s = RunState::new("run-1".into(), "late-gate-loop".into());
    s.nodes.insert("a".into(), node("a", &laps(2)));
    s.nodes.insert("b".into(), node("b", &laps(2)));
    s.loop_states.insert("r".into(), at_lap(2));

    let actions = evaluate_outgoing_edges_with_context(
        &pipeline(),
        &s,
        "b",
        &HashMap::new(),
        &fields("Verdict", "GO"),
    );

    assert_eq!(
        actions,
        vec![SchedulerAction::Spawn {
            node_id: "c".into(),
            iter: 2
        }]
    );
}

#[test]
fn a_gate_that_rejects_on_its_first_lap_re_enters_the_region() {
    let mut s = RunState::new("run-1".into(), "late-gate-loop".into());
    s.nodes.insert("a".into(), node("a", &laps(2)));
    s.nodes.insert("b".into(), node("b", &laps(2)));
    s.nodes.insert("c".into(), node("c", &[(2, DONE)]));
    s.loop_states.insert("r".into(), at_lap(2));

    let actions = evaluate_outgoing_edges_with_context(
        &pipeline(),
        &s,
        "c",
        &HashMap::new(),
        &fields("Status", "User not happy :c"),
    );

    assert_eq!(
        actions,
        vec![
            SchedulerAction::LoopIterStarted {
                loop_node_id: "r".into(),
                iter: 3,
                max_iter: 5
            },
            SchedulerAction::Spawn {
                node_id: "a".into(),
                iter: 3
            },
        ]
    );
}

#[test]
fn a_gate_that_skipped_laps_catches_up_with_the_region() {
    let mut s = RunState::new("run-1".into(), "late-gate-loop".into());
    s.nodes.insert("a".into(), node("a", &laps(4)));
    s.nodes.insert("b".into(), node("b", &laps(4)));
    s.nodes.insert("c".into(), node("c", &[(2, DONE)]));
    s.loop_states.insert("r".into(), at_lap(4));

    let actions = evaluate_outgoing_edges_with_context(
        &pipeline(),
        &s,
        "b",
        &HashMap::new(),
        &fields("Verdict", "GO"),
    );

    assert_eq!(
        actions,
        vec![SchedulerAction::Spawn {
            node_id: "c".into(),
            iter: 4
        }]
    );
}
