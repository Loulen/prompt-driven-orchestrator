//! The ways into a collection other than an edge of its producer (CORE-722): the
//! exit of a loop out of laps. It plays the whole list. A forced route has its
//! own file, `collection_forced_routes_tests`.

use super::collection_entry_tests::{fanned, fields, parse, route, run, RUNNING};
use super::convergence_tests::DONE;
use super::*;
use crate::domain::state::RunState;

/// `check`, alone in its loop of one lap, out of laps: it leaves for the
/// collection, by its edge at the last lap or by a forced route.
pub(super) const LOOPED: &str = r#"
name: looped
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: check, name: check, type: agent, outputs: [{ name: plan }] }
  - { id: side, name: side, type: agent, outputs: [{ name: notes }] }
  - { id: work, name: work, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: check, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: side, port: task } }
  - { source: { node: check, port: plan }, target: { node: check, port: back }, when: { verdict: { eq: FAIL } } }
  - { source: { node: check, port: plan }, target: { node: work, port: plan }, when: { iter: { gte: 1 } } }
  - { source: { node: side, port: notes }, target: { node: work, port: notes } }
  - { source: { node: work, port: out }, target: { node: end, port: result } }
loops:
  - { id: lp, kind: bounded, members: [check], max_iter: 1 }
  - { id: fan, kind: collection, over: topics, members: [work] }
"#;

pub(super) fn items_started(actions: &[SchedulerAction]) -> Vec<i64> {
    let item = |a: &SchedulerAction| match a {
        SchedulerAction::Spawn { node_id, iter } if node_id == "work" => Some(*iter),
        _ => None,
    };
    actions.iter().filter_map(item).collect()
}

/// Whichever of its two edges the pipeline lists first, and once `side` ended.
#[test]
fn a_loop_out_of_laps_plays_the_whole_list_of_the_collection_it_leaves_for() {
    let mut swapped = parse(LOOPED);
    swapped.edges.swap(2, 3);
    let fm = fields(&[
        ("check", "{ verdict: FAIL, topics: [a, b] }"),
        ("side", "{}"),
    ]);
    for pipeline in [parse(LOOPED), swapped] {
        let ends = |s: &RunState, id: &str| {
            let vars = HashMap::new();
            evaluate_outgoing_edges_full(&pipeline, s, id, &vars, &fm[id], &fm)
        };
        let done = run(&[("check", DONE), ("side", DONE)]);
        let left = ends(&done, "check");
        assert_eq!(fanned(&left), [("fan", 2)]);
        assert_eq!(items_started(&left), [1, 2], "{left:?}");

        let held = run(&[("check", DONE), ("side", RUNNING)]);
        assert_eq!(items_started(&ends(&held, "check")), [0; 0]);
        assert_eq!(items_started(&ends(&done, "side")), [1, 2]);
    }
}

/// `a` closes the last lap while `check`, whose edge leaves for the collection
/// with the list, is still at work: nothing is decided without it.
#[test]
fn a_loop_out_of_laps_waits_for_the_member_that_carries_the_list() {
    let yaml = LOOPED
        .replace(
            "  - { id: side,",
            "  - { id: a, name: a, type: agent, outputs: [{ name: out }] }\n  - { id: side,",
        )
        .replace(
            "edges:\n",
            "edges:\n  - { source: { node: check, port: plan }, target: { node: a, port: x }, when: { never: { eq: 1 } } }\n  - { source: { node: a, port: out }, target: { node: check, port: back }, when: { verdict: { eq: FAIL } } }\n",
        )
        .replace("members: [check]", "members: [check, a]");
    let all = fields(&[
        ("a", "verdict: FAIL"),
        ("check", "{ verdict: FAIL, topics: [a, b] }"),
        ("side", "{}"),
    ]);
    let mut ended = all.clone();
    ended.remove("check");
    let at_work = run(&[("a", DONE), ("check", RUNNING), ("side", DONE)]);
    assert_eq!(fanned(&route(&yaml, &at_work, "a", &ended)), []);

    let done = run(&[("a", DONE), ("check", DONE), ("side", DONE)]);
    assert_eq!(fanned(&route(&yaml, &done, "check", &all)), [("fan", 2)]);
}
