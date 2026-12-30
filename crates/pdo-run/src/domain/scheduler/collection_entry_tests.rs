//! A collection fed by several nodes is a convergence like any other (CORE-722):
//! it waits until each of them fired or went elsewhere, then reads its list from
//! the one that carries it.

use super::convergence_tests::{node, DONE};
use super::*;
use crate::domain::state::{NodeStatus, RunState};

const RUNNING: NodeStatus = NodeStatus::Running;

/// `planner` carries the list, `context` may go to `other` instead, and both
/// feed `work`; `start` feeds it too.
const TWO_FEEDERS: &str = r#"
name: two-feeders
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: planner, name: planner, type: agent, outputs: [{ name: plan }] }
  - { id: context, name: context, type: agent, outputs: [{ name: notes }] }
  - { id: work, name: work, type: agent, outputs: [{ name: out }] }
  - { id: other, name: other, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: planner, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: context, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: work, port: task } }
  - { source: { node: context, port: notes }, target: { node: work, port: notes }, when: { route: { eq: go } } }
  - { source: { node: planner, port: plan }, target: { node: work, port: plan } }
  - { source: { node: context, port: notes }, target: { node: other, port: in }, else: true }
  - { source: { node: work, port: out }, target: { node: end, port: result } }
  - { source: { node: other, port: out }, target: { node: end, port: result } }
loops:
  - { id: fan, kind: collection, over: topics, members: [work] }
"#;

/// `planner` lists for two collections, the second also fed by the first.
const CHAINED: &str = r#"
name: chained
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: planner, name: planner, type: agent, outputs: [{ name: plan }] }
  - { id: first, name: first, type: agent, outputs: [{ name: out }] }
  - { id: second, name: second, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: planner, port: task } }
  - { source: { node: planner, port: plan }, target: { node: first, port: plan } }
  - { source: { node: planner, port: plan }, target: { node: second, port: plan } }
  - { source: { node: first, port: out }, target: { node: second, port: parts } }
  - { source: { node: second, port: out }, target: { node: end, port: result } }
loops:
  - { id: fan1, kind: collection, over: topics, members: [first] }
  - { id: fan2, kind: collection, over: topics, members: [second] }
"#;

type Fields = HashMap<String, HashMap<String, serde_yaml::Value>>;

fn parse(yaml: &str) -> PipelineDef {
    pdo_pipeline::domain::pipeline::parse_pipeline(yaml)
        .unwrap()
        .pipeline
}

fn run(nodes: &[(&str, NodeStatus)]) -> RunState {
    let mut s = RunState::new("run-1".into(), "p".into());
    for (id, status) in nodes {
        s.nodes
            .insert((*id).into(), node(id, &[(1, status.clone())]));
    }
    s
}

/// Each producer's frontmatter, from YAML.
fn fields(of: &[(&str, &str)]) -> Fields {
    of.iter()
        .map(|(id, yaml)| ((*id).to_string(), serde_yaml::from_str(yaml).unwrap()))
        .collect()
}

fn route(yaml: &str, s: &RunState, completed: &str, fm: &Fields) -> Vec<SchedulerAction> {
    evaluate_outgoing_edges_full(
        &parse(yaml),
        s,
        completed,
        &HashMap::new(),
        &fm[completed],
        fm,
    )
}

/// The size of the list each region fanned out, 0 for an empty one.
fn fanned(actions: &[SchedulerAction]) -> Vec<(&str, i64)> {
    let mut fanned = Vec::new();
    for action in actions {
        match action {
            SchedulerAction::CollectionStarted {
                region_id,
                total_items,
                ..
            } => fanned.push((region_id.as_str(), *total_items)),
            SchedulerAction::CollectionEmpty { region_id } => fanned.push((region_id.as_str(), 0)),
            _ => {}
        }
    }
    fanned
}

#[test]
fn a_collection_waits_for_all_its_feeders_and_reads_the_list_where_it_is() {
    let fm = fields(&[("planner", "topics: [a, b]"), ("context", "route: go")]);
    for (completed, other) in [("context", "planner"), ("planner", "context")] {
        let held = run(&[(completed, DONE), (other, RUNNING)]);
        assert_eq!(fanned(&route(TWO_FEEDERS, &held, completed, &fm)), []);
        let done = run(&[(completed, DONE), (other, DONE)]);
        assert_eq!(
            fanned(&route(TWO_FEEDERS, &done, completed, &fm)),
            [("fan", 2)],
            "{completed} ended last"
        );
    }
}

#[test]
fn a_collection_no_feeder_lists_for_is_empty() {
    let fm = fields(&[("planner", "topics: none"), ("context", "route: go")]);
    let done = run(&[("planner", DONE), ("context", DONE)]);
    assert_eq!(
        fanned(&route(TWO_FEEDERS, &done, "context", &fm)),
        [("fan", 0)]
    );
}

/// Two lists: the one of the first edge in the pipeline, whoever ended last.
#[test]
fn of_two_lists_the_choice_does_not_depend_on_which_node_ends_last() {
    let fm = fields(&[
        ("planner", "topics: [a, b]"),
        ("context", "{ route: go, topics: [x] }"),
    ]);
    let done = run(&[("planner", DONE), ("context", DONE)]);
    for completed in ["planner", "context"] {
        assert_eq!(
            fanned(&route(TWO_FEEDERS, &done, completed, &fm)),
            [("fan", 1)]
        );
    }
}

/// The last feeder goes elsewhere: no edge fires into the collection now, what
/// the other one listed is still played.
#[test]
fn a_collection_is_released_when_its_last_feeder_takes_another_branch() {
    let fm = fields(&[("planner", "topics: [a, b]"), ("context", "route: around")]);
    let released = |yaml: &str, s: &RunState| {
        let actions = released_collections(&parse(yaml), s, &fm, &HashMap::new());
        fanned(&actions).len()
    };
    let done = run(&[("planner", DONE), ("context", DONE)]);
    assert_eq!(fanned(&route(TWO_FEEDERS, &done, "context", &fm)), []);
    assert_eq!(released(TWO_FEEDERS, &done), 1);

    let at_work = run(&[("planner", DONE), ("context", RUNNING)]);
    assert_eq!(released(TWO_FEEDERS, &at_work), 0, "context may still fire");
    let no_list = run(&[("planner", RUNNING), ("context", DONE)]);
    assert_eq!(released(TWO_FEEDERS, &no_list), 0, "nothing fired");
    let started = run(&[("planner", DONE), ("context", DONE), ("work", RUNNING)]);
    assert_eq!(released(TWO_FEEDERS, &started), 0, "already started");

    let required = TWO_FEEDERS.replace(
        "id: work, name: work, type: agent,",
        "id: work, name: work, type: agent, inputs: [{ name: notes, required: true }],",
    );
    assert_eq!(released(&required, &done), 0, "its required input died");
}

/// The second collection waits for the first one's barrier, which fans it out
/// from the planner's list rather than starting it once, without an item.
#[test]
fn a_collection_fed_by_another_one_waits_for_its_barrier() {
    let fm = fields(&[("planner", "topics: [a, b]")]);
    let mut s = run(&[("planner", DONE)]);
    assert_eq!(
        fanned(&route(CHAINED, &s, "planner", &fm)),
        [("fan1", 2)],
        "the first one alone"
    );

    s.nodes
        .insert("first".into(), node("first", &[(1, DONE), (2, DONE)]));
    s.collection_states.insert(
        "fan1".into(),
        crate::domain::state::CollectionState {
            region_id: "fan1".into(),
            total_items: 2,
            entry: "first".into(),
            members: vec!["first".into()],
            done: false,
        },
    );
    let pipeline = parse(CHAINED);
    let barrier =
        evaluate_collection_barrier(&pipeline, &s, &pipeline.loops[0], &fm, &HashMap::new());
    assert_eq!(fanned(&barrier), [("fan2", 2)]);
}

/// Two empty collections that feed each other end their barriers, and return.
#[test]
fn two_empty_collections_in_a_cycle_do_not_call_each_other_for_ever() {
    let cycle = CHAINED.replace(
        "loops:\n",
        "  - { source: { node: second, port: out }, target: { node: first, port: back } }\nloops:\n",
    );
    let fm = fields(&[("planner", "topics: []")]);
    let s = run(&[("planner", DONE)]);
    let actions = route(&cycle, &s, "planner", &fm);
    assert!(fanned(&actions).contains(&("fan1", 0)), "{actions:?}");
}

/// Both lists are empty: what the two collections feed starts in the same pass,
/// each of them being over.
#[test]
fn what_two_chained_empty_collections_feed_starts_once() {
    let both = CHAINED.replace(
        "loops:\n",
        "  - { source: { node: first, port: out }, target: { node: end, port: result } }\nloops:\n",
    );
    let fm = fields(&[("planner", "topics: []")]);
    let actions = route(&both, &run(&[("planner", DONE)]), "planner", &fm);
    assert_eq!(fanned(&actions), [("fan1", 0), ("fan2", 0)]);
    let ends = actions.iter().filter(|a| **a == SchedulerAction::Complete);
    assert_eq!(ends.count(), 1, "{actions:?}");
}

/// A switch that chose another port feeds the collection nothing.
#[test]
fn a_collection_on_the_port_a_switch_did_not_choose_is_not_released() {
    let mut pipeline = parse(CHAINED);
    pipeline.loops.truncate(1);
    pipeline.nodes[1].node_type = NodeType::Switch;
    let fm = fields(&[("planner", "topics: [a, b]")]);
    let mut s = run(&[("planner", DONE)]);
    for (chosen, released) in [("other", 0), ("plan", 1)] {
        s.switch_states.insert(
            "planner".into(),
            crate::domain::state::SwitchState {
                switch_node_id: "planner".into(),
                chosen_branch: chosen.into(),
                evaluated_at: "t0".into(),
            },
        );
        let actions = released_collections(&pipeline, &s, &fm, &HashMap::new());
        assert_eq!(fanned(&actions).len(), released, "{chosen}");
    }
}

/// `context`, in a loop, leaves by another way: the lap it ends starts no item by
/// itself, the collection starts them all.
#[test]
fn the_end_of_a_lap_never_starts_one_item_of_a_collection_alone() {
    let looped = TWO_FEEDERS.replace(
        "loops:\n",
        "  - { source: { node: context, port: notes }, target: { node: context, port: back }, when: { route: { eq: again } } }\n\
         loops:\n  - { id: lp, kind: bounded, members: [context], max_iter: 3 }\n",
    );
    let pipeline = parse(&looped);
    let fm = fields(&[("planner", "topics: [a, b]"), ("context", "route: around")]);
    let s = run(&[("planner", DONE), ("context", DONE)]);
    let vars = HashMap::new();
    let in_lap = released_in_lap(&pipeline, &s, "context", &fm, &vars);
    assert!(
        !in_lap
            .iter()
            .any(|a| matches!(a, SchedulerAction::Spawn { node_id, .. } if node_id == "work")),
        "{in_lap:?}"
    );
    let released = released_collections(&pipeline, &s, &fm, &vars);
    assert_eq!(fanned(&released), [("fan", 2)]);
}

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

/// A forced route waits for nobody: `side` is still at work.
#[test]
fn a_route_forced_into_a_collection_starts_every_item_at_once() {
    let fm = fields(&[("check", "{ verdict: FAIL, topics: [a, b] }")]);
    for from in ["lp", "check"] {
        let (pipeline, mut s) = forced(from);
        s.nodes.insert("side".into(), node("side", &[(1, RUNNING)]));
        let vars = HashMap::new();
        let routed = evaluate_outgoing_edges_full(&pipeline, &s, "check", &vars, &fm["check"], &fm);
        assert_eq!(fanned(&routed), [("fan", 2)], "{from}");
        assert_eq!(items_started(&routed), [1, 2], "{from}");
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
