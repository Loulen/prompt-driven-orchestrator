//! A collection fed by several nodes is a convergence like any other (CORE-722):
//! it waits until each of them fired or went elsewhere, then reads its list from
//! the one that carries it.

use super::convergence_tests::{node, DONE};
use super::*;
use crate::domain::state::{NodeStatus, RunState};

pub(super) const RUNNING: NodeStatus = NodeStatus::Running;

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

pub(super) type Fields = HashMap<String, HashMap<String, serde_yaml::Value>>;

pub(super) fn parse(yaml: &str) -> PipelineDef {
    pdo_pipeline::domain::pipeline::parse_pipeline(yaml)
        .unwrap()
        .pipeline
}

pub(super) fn run(nodes: &[(&str, NodeStatus)]) -> RunState {
    let mut s = RunState::new("run-1".into(), "p".into());
    for (id, status) in nodes {
        s.nodes
            .insert((*id).into(), node(id, &[(1, status.clone())]));
    }
    s
}

/// Each producer's frontmatter, from YAML.
pub(super) fn fields(of: &[(&str, &str)]) -> Fields {
    of.iter()
        .map(|(id, yaml)| ((*id).to_string(), serde_yaml::from_str(yaml).unwrap()))
        .collect()
}

pub(super) fn route(
    yaml: &str,
    s: &RunState,
    completed: &str,
    fm: &Fields,
) -> Vec<SchedulerAction> {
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
pub(super) fn fanned(actions: &[SchedulerAction]) -> Vec<(&str, i64)> {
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
