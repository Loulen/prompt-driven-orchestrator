//! The node after a collection is told in its prompt that the list was empty, not
//! that its input is « not available yet »: nothing will come.

use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::scheduler::advance::advance_run;

use crate::end_race::command;
use crate::fakes::*;
use crate::halt_at_end::{complete, complete_lap};
use crate::on_demand::prompt_of;

/// `list` gives the `topics` that `item` runs over; `sum` reads what they wrote.
const PIPELINE: &str = r#"name: empty-list
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - id: list
    name: List
    type: agent
    isolated_worktree: false
    outputs: [{ name: out, frontmatter: { topics: { type: list } } }]
  - { id: item, name: Item, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: sum, name: Sum, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: list, port: task } }
  - { source: { node: list, port: out }, target: { node: item, port: topic } }
  - { source: { node: item, port: out }, target: { node: sum, port: work } }
  - { source: { node: sum, port: out }, target: { node: end, port: result } }
loops:
  - { id: fan, kind: collection, over: topics, members: [item] }
"#;

const NO_TOPIC: &str = "---\ntopics: []\n---\n";
const ONE_TOPIC: &str = "---\ntopics: [one]\n---\n";

async fn launched() -> World {
    let w = world();
    seed_frozen(&w, "r1", PIPELINE).await;
    advance_run(&w.runs, "r1").await;
    w
}

#[tokio::test]
async fn the_node_after_an_empty_collection_is_told_that_the_list_was_empty() {
    let w = launched().await;
    complete(&w, "list", NO_TOPIC).await;
    settle().await;

    let prompt = prompt_of(&w, "r1", "sum", 1);

    assert!(
        prompt.contains("- `work`: the list was empty") && prompt.contains("`item`"),
        "{prompt}"
    );
    assert!(!prompt.contains("not available yet"), "{prompt}");
}

/// Started by hand while `list` works: whether the list is empty is not known.
#[tokio::test]
async fn a_node_started_before_the_list_is_known_is_told_its_input_is_not_available_yet() {
    let w = launched().await;
    command(
        &w,
        serde_json::json!({ "kind": "start_node", "node_id": "sum" }),
    )
    .await;

    let prompt = prompt_of(&w, "r1", "sum", 1);

    assert!(prompt.contains("- `work`: not available yet"), "{prompt}");
    assert!(!prompt.contains("the list was empty"), "{prompt}");
}

/// The Retry of `list` gives a topic: `sum` runs again and reads it.
#[tokio::test]
async fn a_list_no_longer_empty_after_a_retry_is_read() {
    let w = launched().await;
    complete(&w, "list", NO_TOPIC).await;
    settle().await;
    let retry = RetryNode {
        run_id: "r1".into(),
        node_id: "list".into(),
        iter: None,
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
    assert_eq!(answer.status(), 200);
    settle().await;
    complete_lap(&w, "list", 2, ONE_TOPIC).await;
    settle().await;
    let item = state(&w, "r1").nodes["item"].iter;
    complete_lap(&w, "item", item, "x").await;
    settle().await;

    let lap = state(&w, "r1").nodes["sum"].iter;
    let prompt = prompt_of(&w, "r1", "sum", lap);

    assert!(!prompt.contains("the list was empty"), "{prompt}");
    assert!(prompt.contains("item/iter-"), "{prompt}");
}
