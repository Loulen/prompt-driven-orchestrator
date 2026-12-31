//! Which nodes make a forced route too late: those its target leads to, once they
//! ran in the lap in progress or are at work.

use super::convergence_tests::{node, DONE};
use super::*;
use crate::domain::state::{CollectionState, NodeState, NodeStatus, RunState};
use NodeStatus::*;

/// `publish -> ship -> close -> end`, `docs -> ship`. `build -> fix -> test` is a
/// loop whose `test` leads back to `build`, and to `fix` which feeds it. `list`
/// feeds the collection of `item`, which `gather` feeds too.
const YAML: &str = r#"
name: too-late
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: docs, name: docs, type: agent, outputs: [{ name: out }] }
  - { id: publish, name: Publish, type: agent, outputs: [{ name: out }] }
  - { id: ship, name: Ship, type: agent, outputs: [{ name: out }] }
  - { id: close, name: close, type: agent, outputs: [{ name: out }] }
  - { id: build, name: build, type: agent, outputs: [{ name: out }] }
  - { id: fix, name: fix, type: agent, outputs: [{ name: out }] }
  - { id: test, name: test, type: agent, outputs: [{ name: out }] }
  - { id: list, name: list, type: agent, outputs: [{ name: out }] }
  - { id: gather, name: gather, type: agent, outputs: [{ name: out }] }
  - { id: item, name: item, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: docs, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: build, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: list, port: task } }
  - { source: { node: docs, port: out }, target: { node: publish, port: in }, when: { verdict: { eq: PASS } } }
  - { source: { node: docs, port: out }, target: { node: ship, port: docs } }
  - { source: { node: publish, port: out }, target: { node: ship, port: in } }
  - { source: { node: ship, port: out }, target: { node: close, port: in } }
  - { source: { node: close, port: out }, target: { node: end, port: result } }
  - { source: { node: build, port: out }, target: { node: fix, port: in } }
  - { source: { node: fix, port: out }, target: { node: test, port: in } }
  - { source: { node: test, port: out }, target: { node: fix, port: again }, when: { verdict: { eq: RETRY } } }
  - { source: { node: test, port: out }, target: { node: build, port: again }, when: { verdict: { eq: FAIL } } }
  - { source: { node: test, port: out }, target: { node: end, port: result }, when: { verdict: { eq: PASS } } }
  - { source: { node: list, port: out }, target: { node: item, port: topic } }
  - { source: { node: list, port: out }, target: { node: gather, port: in }, when: { verdict: { eq: PASS } } }
  - { source: { node: gather, port: out }, target: { node: item, port: more } }
  - { source: { node: item, port: out }, target: { node: end, port: result } }
loops:
  - { id: lp, kind: bounded, members: [build, fix, test], max_iter: 3 }
  - { id: fan, kind: collection, over: topics, members: [item] }
"#;

fn pipeline() -> PipelineDef {
    let parsed = pdo_pipeline::domain::pipeline::parse_pipeline(YAML);
    parsed.expect("fixture parses").pipeline
}

fn run(nodes: &[(&str, &[(i64, NodeStatus)])]) -> RunState {
    let mut s = RunState::new("run-1".into(), "too-late".into());
    let states = nodes.iter().map(|(id, laps)| node(id, laps));
    s.nodes = states.map(|n| (n.node_id.clone(), n)).collect();
    s
}

fn too_late(s: &RunState, target: &str) -> Vec<String> {
    already_ran_after(&pipeline(), s, target)
}

const NOTHING: [&str; 0] = [];

#[test]
fn a_next_node_that_ran_or_is_at_work_refuses_the_route_and_no_other() {
    for status in [Completed, Running, AwaitingUser, Waiting] {
        let s = run(&[("docs", &[(1, DONE)]), ("ship", &[(1, status.clone())])]);
        assert_eq!(too_late(&s, "publish"), ["ship"], "{status:?}");
    }
    for status in [Skipped, Failed, Stopped, Stale, Interrupted] {
        let s = run(&[("docs", &[(1, DONE)]), ("ship", &[(1, status.clone())])]);
        assert_eq!(too_late(&s, "publish"), NOTHING, "{status:?}");
    }
    assert_eq!(
        too_late(&run(&[("docs", &[(1, DONE)])]), "publish"),
        NOTHING
    );
}

/// `ship` leads to `close`, which leads to `End` alone.
#[test]
fn neither_a_node_further_on_nor_end_refuses_the_route() {
    let s = run(&[("close", &[(1, DONE)]), ("end", &[(1, DONE)])]);
    assert_eq!(too_late(&s, "publish"), NOTHING);
    assert_eq!(too_late(&s, "close"), NOTHING);
    assert_eq!(too_late(&s, "end"), NOTHING);
}

#[test]
fn in_a_loop_only_the_lap_in_progress_counts() {
    let lap_2 = |test: &[(i64, NodeStatus)]| {
        run(&[
            ("build", &[(1, DONE), (2, DONE)]),
            ("fix", &[(1, DONE)]),
            ("test", test),
        ])
    };
    assert_eq!(too_late(&lap_2(&[(1, DONE)]), "fix"), NOTHING);
    assert_eq!(too_late(&lap_2(&[(1, Running)]), "fix"), NOTHING);
    // `test` leads back to `fix`, but it is a lap later.
    assert_eq!(too_late(&lap_2(&[(1, DONE)]), "build"), NOTHING);
}

/// `build` and `fix` ran before `test`, not without it: its edges to them lead back.
#[test]
fn a_node_that_leads_to_the_target_does_not_refuse_the_route() {
    let s = run(&[("build", &[(1, DONE)]), ("fix", &[(1, DONE)])]);
    assert_eq!(too_late(&s, "test"), NOTHING);
}

/// The collection of `item`, `total` items long, whose barrier fired or not.
fn fanned(item: Option<NodeState>, total: i64, done: bool) -> RunState {
    let mut s = run(&[("list", &[(1, DONE)])]);
    s.nodes.extend(item.map(|n| ("item".to_string(), n)));
    let fan = CollectionState {
        region_id: "fan".into(),
        total_items: total,
        done,
        entry: "item".into(),
        members: vec!["item".into()],
    };
    s.collection_states.insert("fan".into(), fan);
    s
}

#[test]
fn a_next_node_that_is_a_collection_ran_once_it_is_over_or_while_an_item_is_at_work() {
    let item = |laps: &[(i64, NodeStatus)]| Some(node("item", laps));
    let ran = [
        fanned(item(&[(1, DONE), (2, DONE)]), 2, true),
        fanned(item(&[(1, Running), (2, DONE)]), 2, false),
        fanned(item(&[(1, Running), (2, Failed)]), 2, false),
        fanned(item(&[(1, Waiting), (2, Waiting)]), 2, false),
        // An empty list: it was read, and will not be read again.
        fanned(None, 0, true),
    ];
    for s in ran {
        assert_eq!(too_late(&s, "gather"), ["item"], "{:?}", s.nodes);
    }
    let to_play = [
        run(&[("list", &[(1, DONE)])]),
        fanned(item(&[(1, DONE), (2, Failed)]), 2, false),
        fanned(item(&[(1, Stopped), (2, DONE)]), 2, false),
    ];
    for s in to_play {
        assert_eq!(too_late(&s, "gather"), NOTHING, "{:?}", s.nodes);
    }
}

#[test]
fn the_reason_names_the_node_that_ran_and_the_gesture_that_runs_the_target() {
    let reason = |s: &RunState| too_late_reason(&pipeline(), s, "publish", &["ship".into()]);
    assert_eq!(
        reason(&run(&[("ship", &[(1, DONE)])])),
        "The route to 'Publish' (id publish) is refused: 'Ship' (id ship) already ran without \
         it. To run 'Publish', use its ▶ (pdo node start run-1 publish)."
    );
    let ran_too = reason(&run(&[("publish", &[(1, DONE)]), ("ship", &[(1, DONE)])]));
    assert!(ran_too.contains("already ran. To run"), "{ran_too}");
}
