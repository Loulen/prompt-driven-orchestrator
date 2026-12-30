//! A forced route is what its source fires (ADR-0011): its target is not pruned
//! before it is launched, a branch the route replaces is.

use super::convergence_tests::{node, DONE};
use super::*;
use crate::domain::state::{LoopState, NodeStatus, RunState, RunStatus};

type Fields = HashMap<String, serde_yaml::Value>;

/// `gen -> okn -> last -> end` on a pass, else `gen` halts the Run; `join` reads
/// `okn` and `side`. `build -> check` is a loop left for `ship` on a PASS, for
/// `escalate` on an ASK.
const YAML: &str = r#"
name: forced-route
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gen, name: gen, type: agent, outputs: [{ name: out }] }
  - { id: okn, name: okn, type: agent, inputs: [{ name: in }], outputs: [{ name: out }] }
  - { id: last, name: last, type: agent, inputs: [{ name: in, required: true }], outputs: [{ name: out }] }
  - { id: side, name: side, type: agent, outputs: [{ name: out }] }
  - { id: join, name: join, type: agent, outputs: [{ name: out }] }
  - { id: build, name: build, type: agent, outputs: [{ name: out }] }
  - { id: check, name: check, type: agent, outputs: [{ name: out }] }
  - { id: ship, name: ship, type: agent, outputs: [{ name: out }] }
  - { id: escalate, name: escalate, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: gen, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: side, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: build, port: task } }
  - { source: { node: gen, port: out }, target: { node: okn, port: in }, when: { verdict: { eq: pass } } }
  - { source: { node: gen, port: out }, target: { node: end, port: result }, else: true, reason: "gen said {verdict}" }
  - { source: { node: okn, port: out }, target: { node: last, port: in } }
  - { source: { node: last, port: out }, target: { node: end, port: result } }
  - { source: { node: okn, port: out }, target: { node: join, port: a } }
  - { source: { node: side, port: out }, target: { node: join, port: b } }
  - { source: { node: build, port: out }, target: { node: check, port: in } }
  - { source: { node: check, port: out }, target: { node: build, port: in }, when: { verdict: { eq: FAIL } } }
  - { source: { node: check, port: out }, target: { node: ship, port: in }, when: { verdict: { eq: PASS } } }
  - { source: { node: check, port: out }, target: { node: escalate, port: in }, when: { verdict: { eq: ASK } } }
loops:
  - { id: work_loop, kind: bounded, members: [build, check], max_iter: 2 }
"#;

fn pipeline() -> PipelineDef {
    pdo_pipeline::domain::pipeline::parse_pipeline(YAML)
        .expect("fixture parses")
        .pipeline
}

/// A `Running` Run with these nodes, each at its last lap, and this forced route.
fn run(route: Option<(&str, &str)>, nodes: &[(&str, &[(i64, NodeStatus)])]) -> RunState {
    let mut s = RunState::new("run-1".into(), "forced-route".into());
    s.status = RunStatus::Running;
    for (id, laps) in nodes {
        s.nodes.insert((*id).into(), node(id, laps));
    }
    if let Some((from, target)) = route {
        s.forced_routes.insert(from.into(), target.into());
    }
    s
}

fn said(verdicts: &[(&str, &str)]) -> HashMap<String, Fields> {
    verdicts
        .iter()
        .map(|(id, v)| {
            let fields = HashMap::from([("verdict".to_string(), (*v).into())]);
            ((*id).to_string(), fields)
        })
        .collect()
}

fn unreachable(s: &RunState, by_node: &HashMap<String, Fields>) -> Vec<String> {
    unreachable_nodes(&pipeline(), s, by_node, &HashMap::new())
        .into_iter()
        .map(|skip| skip.node_id)
        .collect()
}

/// `gen` said no and halted the Run, which a `force_route` re-opened: its nodes
/// not started yet, but the loop's, which is at work.
fn reopened(route: Option<(&str, &str)>) -> Vec<String> {
    let s = run(
        route,
        &[
            ("gen", &[(1, DONE)]),
            ("build", &[(1, NodeStatus::Running)]),
        ],
    );
    unreachable(&s, &said(&[("gen", "no")]))
}

#[test]
fn the_target_of_a_forced_route_not_launched_yet_is_reachable_with_what_follows() {
    assert_eq!(reopened(None), ["okn", "last"], "nothing forced: both die");
    assert!(reopened(Some(("gen", "okn"))).is_empty());
}

/// `last` has no edge from `gen`, and its required input will never come.
#[test]
fn a_route_forced_to_a_node_its_source_has_no_edge_into_keeps_it_reachable() {
    assert_eq!(reopened(Some(("gen", "last"))), ["okn"]);
}

/// `end` is still reached through `last`: pruning `okn`, which fed it, launches
/// it when nobody has yet, and asks the user nothing.
#[test]
fn pruning_what_feeds_the_target_of_a_forced_route_launches_it() {
    let released = |route| {
        let mut s = run(route, &[("gen", &[(1, DONE)])]);
        let mut okn = node("okn", &[(1, NodeStatus::Skipped)]);
        okn.pruned = true;
        s.nodes.insert("okn".into(), okn);
        let by_node = said(&[("gen", "pass")]);
        released_by_pruning(&pipeline(), &s, &["okn".into()], &by_node, &HashMap::new())
    };
    let last = SchedulerAction::Spawn {
        node_id: "last".into(),
        iter: 1,
    };
    assert_eq!(released(Some(("gen", "last"))), vec![last]);
    assert!(
        matches!(released(None)[..], [SchedulerAction::Interrupt { .. }]),
        "nothing forced: parked"
    );
}

/// The route may still come: its source is at work.
#[test]
fn a_route_forced_from_a_node_at_work_keeps_its_target_reachable() {
    let nodes: &[(&str, &[(i64, NodeStatus)])] = &[
        ("gen", &[(1, DONE)]),
        ("side", &[(1, NodeStatus::Running)]),
        ("build", &[(1, NodeStatus::Running)]),
    ];
    let s = run(Some(("side", "last")), nodes);
    assert_eq!(unreachable(&s, &said(&[("gen", "no")])), ["okn"]);
}

/// `gen` said pass, but its route goes elsewhere: nobody will launch `okn`.
#[test]
fn a_branch_a_forced_route_replaced_is_unreachable() {
    let s = run(Some(("gen", "side")), &[("gen", &[(1, DONE)])]);
    assert_eq!(unreachable(&s, &said(&[("gen", "pass")])), ["okn", "last"]);
}

#[test]
fn a_join_waits_for_the_branch_a_forced_route_is_about_to_launch() {
    let side_ends = |route| {
        let s = run(route, &[("gen", &[(1, DONE)]), ("side", &[(1, DONE)])]);
        let none = HashMap::new();
        let by_node = said(&[("gen", "no")]);
        evaluate_outgoing_edges_full(&pipeline(), &s, "side", &none, &none, &by_node)
    };
    let join = SchedulerAction::Spawn {
        node_id: "join".into(),
        iter: 1,
    };
    assert_eq!(side_ends(None), vec![join]);
    assert_eq!(side_ends(Some(("gen", "okn"))), vec![]);
}

fn lap_two() -> LoopState {
    LoopState {
        loop_node_id: "work_loop".into(),
        current_iter: 2,
        max_iter: 2,
        break_received: false,
        done: false,
    }
}

/// `check` ended lap 2, the last one, with this verdict.
fn loop_left(route: Option<(&str, &str)>, verdict: &str) -> Vec<String> {
    let laps: &[(i64, NodeStatus)] = &[(1, DONE), (2, DONE)];
    let mut s = run(route, &[("build", laps), ("check", laps)]);
    s.loop_states.insert("work_loop".into(), lap_two());
    unreachable(&s, &said(&[("check", verdict)]))
}

#[test]
fn a_route_forced_from_an_exhausted_loop_keeps_its_target_reachable() {
    let forced = Some(("work_loop", "escalate"));
    assert_eq!(loop_left(None, "FAIL"), ["ship", "escalate"]);
    assert_eq!(loop_left(forced, "FAIL"), ["ship"]);
    assert_eq!(loop_left(forced, "PASS"), ["escalate"], "never taken");
}

/// `check` still has to end the lap that takes the route.
#[test]
fn a_route_forced_from_a_loop_at_work_keeps_its_target_reachable() {
    let nodes: &[(&str, &[(i64, NodeStatus)])] = &[
        ("gen", &[(1, DONE)]),
        ("build", &[(1, DONE)]),
        ("check", &[(1, NodeStatus::Running)]),
    ];
    let s = run(Some(("work_loop", "last")), nodes);
    assert_eq!(unreachable(&s, &said(&[("gen", "no")])), ["okn"]);
}

/// `build` just ended lap 2: `check`, which closes it, is not launched yet.
#[test]
fn a_route_forced_from_a_loop_between_two_members_keeps_its_target_reachable() {
    let mut s = run(
        Some(("work_loop", "escalate")),
        &[("build", &[(1, DONE), (2, DONE)]), ("check", &[(1, DONE)])],
    );
    s.loop_states.insert("work_loop".into(), lap_two());
    let by_node = said(&[("check", "FAIL")]);
    assert!(!unreachable(&s, &by_node).contains(&"escalate".to_string()));
    s.nodes.remove("check");
    assert!(!unreachable(&s, &HashMap::new()).contains(&"escalate".to_string()));
}

/// `join` waits for `side`, at work: its route to `last` will come.
#[test]
fn a_route_forced_from_a_node_that_may_still_run_keeps_its_target_reachable() {
    let nodes: &[(&str, &[(i64, NodeStatus)])] = &[
        ("gen", &[(1, DONE)]),
        ("side", &[(1, NodeStatus::Running)]),
        ("build", &[(1, NodeStatus::Running)]),
    ];
    let by_node = said(&[("gen", "no")]);
    let s = run(Some(("join", "last")), nodes);
    assert_eq!(unreachable(&s, &by_node), ["okn"]);
}

/// Each is the only way to the other, or to itself: no route will ever come.
#[test]
fn a_route_forced_from_a_node_only_its_target_leads_to_keeps_nothing_alive() {
    let nodes: &[(&str, &[(i64, NodeStatus)])] = &[("gen", &[(1, DONE)])];
    let by_node = said(&[("gen", "no")]);
    let mut s = run(Some(("last", "okn")), nodes);
    assert_eq!(unreachable(&s, &by_node), ["okn", "last"]);
    s.forced_routes.insert("okn".into(), "last".into());
    assert_eq!(unreachable(&s, &by_node), ["okn", "last"]);
}

/// A Retry before the loop reset its entry and opened lap 3 (`loop_relap`): the
/// target runs that lap, a back-edge of lap 1 would be dropped as stale.
#[test]
fn the_entry_of_a_loop_a_forced_route_launches_again_runs_the_lap_in_progress() {
    let mut s = run(Some(("gen", "build")), &[("gen", &[(1, DONE)])]);
    s.loop_states.insert(
        "work_loop".into(),
        LoopState {
            current_iter: 3,
            max_iter: 4,
            ..lap_two()
        },
    );
    // Fed by `Start`, it would be the readiness sweep's to launch.
    let mut p = pipeline();
    p.edges
        .retain(|e| (e.source.node.as_str(), e.target.node.as_str()) != ("start", "build"));
    let owed = owed_by_forced_routes(&p, &s, &said(&[("gen", "no")]), &HashMap::new());
    let build = SchedulerAction::Spawn {
        node_id: "build".into(),
        iter: 3,
    };
    assert_eq!(owed, vec![build]);
}
