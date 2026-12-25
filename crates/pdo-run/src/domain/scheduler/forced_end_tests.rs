//! A route forced to `End` is not forgotten while the Run waits for its
//! started nodes (CORE-669): `End` is not dead as long as the route can still
//! arrive, and a route that never can hides no `unrouted` park (ADR-0011).

use super::convergence_tests::{node, DONE};
use super::*;
use crate::domain::state::{LoopState, NodeStatus, RunState, RunStatus, PARK_UNROUTED};

type Fields = HashMap<String, serde_yaml::Value>;

/// `a -> b` on a PASS, `b -> end`; `slow` leads nowhere. `review` is on demand
/// and feeds `after`; `work -> check` is a loop that leads nowhere either.
const YAML: &str = r#"
name: forced-end
wait_for_started_nodes: true
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: a, name: a, type: agent, outputs: [{ name: out }] }
  - { id: b, name: b, type: agent, outputs: [{ name: out }] }
  - { id: slow, name: slow, type: agent, outputs: [{ name: out }] }
  - { id: next, name: next, type: agent, outputs: [{ name: out }] }
  - { id: review, name: review, type: agent, on_demand: true, outputs: [{ name: out }] }
  - { id: after, name: after, type: agent, outputs: [{ name: out }] }
  - { id: both, name: both, type: agent, outputs: [{ name: out }] }
  - { id: work, name: work, type: agent, outputs: [{ name: out }] }
  - { id: check, name: check, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: a, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: slow, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: work, port: task } }
  - { source: { node: a, port: out }, target: { node: b, port: in }, when: { verdict: { eq: PASS } } }
  - { source: { node: b, port: out }, target: { node: end, port: result } }
  - { source: { node: slow, port: out }, target: { node: next, port: in } }
  - { source: { node: review, port: out }, target: { node: after, port: in } }
  - { source: { node: slow, port: out }, target: { node: both, port: in } }
  - { source: { node: after, port: out }, target: { node: both, port: in } }
  - { source: { node: work, port: out }, target: { node: check, port: in } }
  - { source: { node: check, port: out }, target: { node: work, port: in }, when: { verdict: { eq: FAIL } } }
loops:
  - { id: work_loop, kind: bounded, members: [work, check], max_iter: 2 }
"#;

fn pipeline() -> PipelineDef {
    pdo_pipeline::domain::pipeline::parse_pipeline(YAML)
        .expect("fixture parses")
        .pipeline
}

/// A `Running` Run with these nodes on lap 1, and the route `from -> end`.
fn run(from: Option<&str>, nodes: &[(&str, NodeStatus)]) -> RunState {
    let mut s = RunState::new("run-1".into(), "forced-end".into());
    s.status = RunStatus::Running;
    for (id, status) in nodes {
        s.nodes
            .insert((*id).into(), node(id, &[(1, status.clone())]));
    }
    if let Some(from) = from {
        s.forced_routes.insert(from.into(), "end".into());
    }
    s
}

fn prune(s: &mut RunState, id: &str) {
    let mut pruned = node(id, &[(1, NodeStatus::Skipped)]);
    pruned.pruned = true;
    s.nodes.insert(id.into(), pruned);
}

fn verdict(value: &str) -> Fields {
    HashMap::from([("verdict".to_string(), value.into())])
}

/// `a` said FAIL, and so did `check`.
fn frontmatter() -> HashMap<String, Fields> {
    HashMap::from([
        ("a".to_string(), verdict("FAIL")),
        ("check".to_string(), verdict("FAIL")),
    ])
}

/// What the Run does when `id` completes.
fn on_completion(
    s: &RunState,
    id: &str,
    by_node: &HashMap<String, Fields>,
) -> Vec<SchedulerAction> {
    let none = HashMap::new();
    let fields = by_node.get(id).unwrap_or(&none);
    evaluate_outgoing_edges_full(&pipeline(), s, id, &none, fields, by_node)
}

fn parks_unrouted(actions: &[SchedulerAction]) -> bool {
    actions.iter().any(
        |a| matches!(a, SchedulerAction::Interrupt { reason_code, .. } if reason_code == PARK_UNROUTED),
    )
}

#[test]
fn a_route_forced_from_a_settled_node_ends_the_run_after_the_last_node() {
    let mut s = run(Some("a"), &[("a", DONE), ("next", DONE), ("slow", DONE)]);
    prune(&mut s, "b");
    let none = HashMap::new();

    assert_eq!(on_completion(&s, "next", &frontmatter()), vec![]);
    assert_eq!(
        end_reached_action(&pipeline(), &s, &frontmatter(), &none),
        Some(SchedulerAction::Complete)
    );
}

#[test]
fn pruning_the_way_to_end_does_not_park_a_run_whose_route_is_forced() {
    let released = |from: Option<&str>| {
        let mut s = run(from, &[("a", DONE), ("slow", NodeStatus::Running)]);
        prune(&mut s, "b");
        released_by_pruning(
            &pipeline(),
            &s,
            &["b".into()],
            &frontmatter(),
            &HashMap::new(),
        )
    };
    assert_eq!(released(Some("a")), vec![]);
    assert!(parks_unrouted(&released(None)), "nothing forced: parked");
}

/// The source has not settled yet, but it still can: the route is waited for.
#[test]
fn a_route_forced_from_a_node_that_may_still_run_holds_the_park() {
    let cases = [
        ("slow", vec![("a", DONE), ("slow", NodeStatus::Running)]),
        ("next", vec![("a", DONE), ("slow", NodeStatus::Running)]),
        (
            "work_loop",
            vec![("a", DONE), ("work", NodeStatus::Running)],
        ),
        ("work_loop", vec![("a", DONE), ("work", DONE)]),
        ("after", vec![("a", DONE), ("review", NodeStatus::Running)]),
    ];
    for (from, nodes) in cases {
        let s = run(Some(from), &nodes);
        let actions = on_completion(&s, "a", &frontmatter());
        assert_eq!(actions, vec![], "forced from {from}, {nodes:?}");
    }
}

/// No node will ever carry the route: the user is asked, as without it.
#[test]
fn a_forced_route_that_can_never_arrive_does_not_hide_the_park() {
    for (from, why) in [
        ("b", "dead"),
        ("review", "on demand, never launched"),
        ("after", "fed by a node on demand alone"),
        ("both", "waits for a node fed by a node on demand alone"),
    ] {
        let s = run(Some(from), &[("a", DONE), ("slow", DONE)]);
        assert!(
            parks_unrouted(&on_completion(&s, "a", &frontmatter())),
            "forced from {from}: {why}"
        );
    }
}

/// The route of a loop is taken by the lap that asks for another one. A loop
/// that left on a PASS never takes it, one that asked for a lap does.
#[test]
fn a_loop_forced_to_end_arrives_only_when_it_leaves_by_its_back_edge() {
    let mut s = run(
        Some("work_loop"),
        &[
            ("a", DONE),
            ("slow", DONE),
            ("next", DONE),
            ("work", DONE),
            ("check", DONE),
        ],
    );
    s.loop_states.insert(
        "work_loop".into(),
        LoopState {
            loop_node_id: "work_loop".into(),
            current_iter: 1,
            max_iter: 2,
            break_received: false,
            done: false,
        },
    );
    prune(&mut s, "b");
    let none = HashMap::new();

    let mut passed = frontmatter();
    passed.insert("check".into(), verdict("PASS"));
    assert!(parks_unrouted(&on_completion(&s, "next", &passed)));
    assert_eq!(end_reached_action(&pipeline(), &s, &passed, &none), None);

    assert_eq!(on_completion(&s, "next", &frontmatter()), vec![]);
    assert_eq!(
        end_reached_action(&pipeline(), &s, &frontmatter(), &none),
        Some(SchedulerAction::Complete)
    );
}
