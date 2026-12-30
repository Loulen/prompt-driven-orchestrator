//! The ways into a collection other than an edge of its producer (CORE-722): the
//! exit of a loop out of laps, a forced route. Each plays the whole list.

use super::collection_entry_tests::{fanned, fields, parse, route, run, RUNNING};
use super::convergence_tests::{node, DONE};
use super::*;
use crate::domain::state::RunState;

/// `check`, alone in its loop of one lap, out of laps: it leaves for the
/// collection, by its edge at the last lap or by a forced route.
const LOOPED: &str = r#"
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

fn items_started(actions: &[SchedulerAction]) -> Vec<i64> {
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

/// `check` said FAIL: its own edge does not fire, the route goes in its place.
fn forced(from: &str) -> (PipelineDef, RunState) {
    let yaml = LOOPED.replace("{ iter: { gte: 1 } }", "{ verdict: { eq: PASS } }");
    let mut s = run(&[("check", DONE)]);
    s.forced_routes.insert(from.into(), "work".into());
    (parse(&yaml), s)
}

/// The route replaces the condition, not the wait: `side`, at work, holds the
/// items though `check` has the list, and its end starts them.
#[test]
fn a_route_forced_into_a_collection_waits_for_its_other_producer() {
    let fm = fields(&[
        ("check", "{ verdict: FAIL, topics: [a, b] }"),
        ("side", "{}"),
    ]);
    let vars = HashMap::new();
    for from in ["lp", "check"] {
        let (pipeline, mut s) = forced(from);
        let ends = |s: &RunState, id: &str| {
            evaluate_outgoing_edges_full(&pipeline, s, id, &vars, &fm[id], &fm)
        };
        s.nodes.insert("side".into(), node("side", &[(1, RUNNING)]));
        assert_eq!(ends(&s, "check"), [], "{from}");
        let owed = |s: &RunState| owed_by_forced_routes(&pipeline, s, &fm, &vars);
        assert_eq!(owed(&s), [], "{from}");

        s.nodes.insert("side".into(), node("side", &[(1, DONE)]));
        assert_eq!(fanned(&ends(&s, "side")), [("fan", 2)], "{from}");
        assert_eq!(items_started(&ends(&s, "side")), [1, 2], "{from}");
    }
}

/// A producer that can no longer run is not awaited: `side`, never started, is
/// fed by the verdict `check` did not give, or was skipped with its branch.
#[test]
fn a_route_forced_into_a_collection_does_not_wait_for_a_dead_producer() {
    let fm = fields(&[("check", "{ verdict: FAIL, topics: [a, b] }")]);
    let mut pruned = node("side", &[(1, crate::domain::state::NodeStatus::Skipped)]);
    pruned.pruned = true;
    for from in ["lp", "check"] {
        for side in [None, Some(pruned.clone())] {
            let (mut pipeline, mut s) = forced(from);
            pipeline.edges[1].source = pipeline.edges[3].source.clone();
            pipeline.edges[1].when = pipeline.edges[3].when.clone();
            s.nodes.extend(side.map(|side| ("side".to_string(), side)));
            let vars = HashMap::new();
            let routed =
                evaluate_outgoing_edges_full(&pipeline, &s, "check", &vars, &fm["check"], &fm);
            assert_eq!(fanned(&routed), [("fan", 2)], "{from}");
            assert_eq!(items_started(&routed), [1, 2], "{from}");
        }
    }
}

/// `check` has no list, `side` may bring one: the route waits for it, keeps the
/// collection from being skipped, and plays it even though it fires nothing.
#[test]
fn a_route_forced_into_a_collection_waits_for_a_producer_that_may_carry_the_list() {
    let fm = fields(&[
        ("check", "verdict: FAIL"),
        ("side", "{ go: no, topics: [a, b] }"),
    ]);
    let vars = HashMap::new();
    for from in ["lp", "check"] {
        let (mut pipeline, mut s) = forced(from);
        pipeline.edges[4].when = Some(serde_yaml::from_str("{ go: { eq: yes } }").unwrap());
        s.nodes.insert("side".into(), node("side", &[(1, RUNNING)]));
        let routed = evaluate_outgoing_edges_full(&pipeline, &s, "check", &vars, &fm["check"], &fm);
        assert_eq!(routed, [], "{from}");
        assert_eq!(
            owed_by_forced_routes(&pipeline, &s, &fm, &vars),
            [],
            "{from}"
        );

        s.nodes.insert("side".into(), node("side", &[(1, DONE)]));
        assert_eq!(unreachable_nodes(&pipeline, &s, &fm, &vars), [], "{from}");
        let owed = owed_by_forced_routes(&pipeline, &s, &fm, &vars);
        assert_eq!(items_started(&owed), [1, 2], "{from}");
        let released = released_collections(&pipeline, &s, &fm, &vars);
        assert!(released.is_empty() || released == owed, "{released:?}");
    }
}

/// Once played, the collection is started neither by the route again, nor for a
/// launch it would still owe: an empty one leaves no trace of its node.
#[test]
fn a_route_forced_into_a_collection_already_over_starts_nothing() {
    let fm = fields(&[("check", "{ verdict: FAIL, topics: [] }"), ("side", "{}")]);
    let vars = HashMap::new();
    let (pipeline, mut s) = forced("lp");
    s.nodes.insert("side".into(), node("side", &[(1, DONE)]));
    let ends = |s: &RunState| {
        evaluate_outgoing_edges_full(&pipeline, s, "check", &vars, &fm["check"], &fm)
    };
    assert_eq!(fanned(&ends(&s)), [("fan", 0)]);
    s.collection_states.insert(
        "fan".into(),
        crate::domain::state::CollectionState {
            region_id: "fan".into(),
            total_items: 0,
            entry: String::new(),
            members: Vec::new(),
            done: true,
        },
    );
    assert_eq!(ends(&s), []);
    assert_eq!(owed_by_forced_routes(&pipeline, &s, &fm, &vars), []);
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

/// `side` lists too, after `check` in the pipeline: routed in the same pass, both
/// name the list the forced route reads.
#[test]
fn every_node_routed_beside_a_forced_route_names_the_same_list() {
    let fm = fields(&[
        ("check", "{ verdict: FAIL, topics: [a, b] }"),
        ("side", "topics: [x]"),
    ]);
    let (pipeline, mut s) = forced("lp");
    s.nodes.insert("side".into(), node("side", &[(1, DONE)]));
    let vars = HashMap::new();
    let ends = |id: &str| evaluate_outgoing_edges_full(&pipeline, &s, id, &vars, &fm[id], &fm);
    assert_eq!(items_started(&ends("check")), [1, 2]);
    assert_eq!(ends("side"), ends("check"));
}

/// `Start` feeds the collection too: it never ends, and holds nothing.
#[test]
fn a_forced_route_that_waited_is_not_held_by_start() {
    let fm = fields(&[
        ("check", "verdict: FAIL"),
        ("side", "{ go: no, topics: [a, b] }"),
    ]);
    let (mut pipeline, mut s) = forced("lp");
    pipeline.edges[4].when = Some(serde_yaml::from_str("{ go: { eq: yes } }").unwrap());
    let mut from_start = pipeline.edges[0].clone();
    from_start.target.node = "work".into();
    pipeline.edges.push(from_start);
    s.nodes.insert("side".into(), node("side", &[(1, DONE)]));
    let owed = owed_by_forced_routes(&pipeline, &s, &fm, &HashMap::new());
    assert_eq!(items_started(&owed), [1, 2]);
}

/// The route comes from `side`, at work, which has no edge into the collection
/// and carries the list: `check`, its only producer, has none.
#[test]
fn a_collection_without_a_list_waits_for_the_route_forced_to_it() {
    let fm = fields(&[("check", "verdict: OK"), ("side", "topics: [a, b]")]);
    let mut pipeline = parse(LOOPED);
    pipeline.edges[4].target.node = "end".into();
    let vars = HashMap::new();
    let mut s = run(&[("check", DONE), ("side", RUNNING)]);
    let ends = |s: &RunState, id: &str| {
        evaluate_outgoing_edges_full(&pipeline, s, id, &vars, &fm[id], &fm)
    };
    assert_eq!(fanned(&ends(&s, "check")), [("fan", 0)], "nothing forced");
    s.forced_routes.insert("side".into(), "work".into());
    assert_eq!(ends(&s, "check"), []);

    s.nodes.insert("side".into(), node("side", &[(1, DONE)]));
    assert_eq!(items_started(&ends(&s, "side")), [1, 2]);
}
