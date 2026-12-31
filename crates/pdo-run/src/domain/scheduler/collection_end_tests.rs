//! The end of a Run past a closed collection, evaluated again (ADR-0086).

use super::convergence_tests::{node, DONE};
use super::*;
use crate::domain::state::{CollectionState, NodeStatus, RunState, RunStatus};

/// `item`, a collection of two laps, leads to `End` and its barrier fired. A
/// lap run again since holds the Run open until it settles, as an ordinary
/// producer of `End` does.
#[test]
fn a_closed_collection_reaches_end_only_while_all_its_laps_are_settled() {
    let yaml = r#"
name: collection-end
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: item, name: Item, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: item, port: task } }
  - { source: { node: item, port: out }, target: { node: end, port: result } }
loops:
  - { id: fan, kind: collection, over: topics, members: [item] }
"#;
    let pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(yaml)
        .expect("fixture parses")
        .pipeline;
    for (lap_2, end) in [
        (DONE, Some(SchedulerAction::Complete)),
        (NodeStatus::Running, None),
        (NodeStatus::Stopped, None),
    ] {
        let mut s = RunState::new("run-1".into(), "collection-end".into());
        s.status = RunStatus::Running;
        s.nodes.insert(
            "item".into(),
            node("item", &[(1, DONE), (2, lap_2.clone())]),
        );
        s.collection_states.insert(
            "fan".into(),
            CollectionState {
                region_id: "fan".into(),
                total_items: 2,
                done: true,
                entry: "item".into(),
                members: vec!["item".into()],
            },
        );
        assert_eq!(
            end_reached_action(&pipeline, &s, &HashMap::new(), &HashMap::new()),
            end,
            "lap 2 {lap_2:?}"
        );
    }
}

/// The `reason:` of the exit reads the first item. A list found empty has none:
/// a file an earlier, longer list left there is not read (CORE-724).
#[test]
fn an_empty_list_reads_nothing_of_a_first_item_left_on_disk() {
    let yaml = r#"
name: collection-end-reason
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: item, name: Item, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: item, port: task } }
  - { source: { node: item, port: out }, target: { node: end, port: result }, reason: "stop: {verdict}" }
loops:
  - { id: fan, kind: collection, over: topics, members: [item] }
"#;
    let pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(yaml)
        .expect("fixture parses")
        .pipeline;
    let wrote = |verdict: &str| HashMap::from([("verdict".to_string(), verdict.into())]);
    let frontmatter = HashMap::from([
        (first_item_key("item"), wrote("ALPHA")),
        ("item".to_string(), wrote("BETA")),
    ]);
    for (total_items, message) in [(1, "stop: ALPHA"), (0, "stop: {verdict}")] {
        let mut s = RunState::new("run-1".into(), "collection-end-reason".into());
        s.status = RunStatus::Running;
        s.nodes.insert("item".into(), node("item", &[(1, DONE)]));
        s.collection_states.insert(
            "fan".into(),
            CollectionState {
                region_id: "fan".into(),
                total_items,
                done: true,
                entry: "item".into(),
                members: vec!["item".into()],
            },
        );
        assert_eq!(
            end_reached_action(&pipeline, &s, &frontmatter, &HashMap::new()),
            Some(SchedulerAction::Halt {
                message: message.into()
            }),
            "{total_items} items"
        );
    }
}
