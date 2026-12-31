//! A collection that leads to `End` with an unconditional `reason:` halts the
//! Run on it once every item has ended, with the fields of the first item
//! (CORE-724). An exit with a condition is not concerned.

use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::fakes::*;
use crate::halt_at_end::{complete, complete_lap, ends, waiting, TWO_TOPICS};

const NO_TOPIC: &str = "---\ntopics: []\n---\n";
const THREE_TOPICS: &str = "---\ntopics: [one, two, three]\n---\n";
const ALPHA: (i64, &str) = (1, "---\nverdict: ALPHA\n---\n");
const BETA: (i64, &str) = (2, "---\nverdict: BETA\n---\n");

const STOP: &str = r#", reason: "stop: {verdict}""#;

/// `list → item` (a collection over the `topics` of `list`), beside `slow`. Each
/// of `exits` is what an edge `item → end` carries; `more` are other edges.
pub fn fan(exits: &[&str], more: &str) -> String {
    let exits: String = exits
        .iter()
        .map(|exit| {
            format!("  - {{ source: {{ node: item, port: out }}, target: {{ node: end, port: result }}{exit} }}\n")
        })
        .collect();
    format!(
        r#"name: collection-end-reason
version: "1.0"
nodes:
  - {{ id: start, name: Start, type: start, outputs: [{{ name: user_prompt }}] }}
  - id: list
    name: List
    type: agent
    isolated_worktree: false
    inputs: [{{ name: task }}]
    outputs: [{{ name: out, frontmatter: {{ topics: {{ type: list }} }} }}]
  - {{ id: item, name: Item, type: agent, isolated_worktree: false, inputs: [{{ name: task }}], outputs: [{{ name: out }}] }}
{slow}  - {{ id: end, name: End, type: end, inputs: [{{ name: result }}] }}
edges:
  - {{ source: {{ node: start, port: user_prompt }}, target: {{ node: list, port: task }} }}
  - {{ source: {{ node: list, port: out }}, target: {{ node: item, port: task }} }}
{exits}{more}loops:
  - {{ id: fan, kind: collection, over: topics, members: [item] }}
"#,
        slow = if more.is_empty() { "" } else { SLOW },
    )
}

const SLOW: &str = "  - { id: slow, name: Slow, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }\n";
const START_TO_SLOW: &str =
    "  - { source: { node: start, port: user_prompt }, target: { node: slow, port: task } }\n";
const SLOW_TO_END: &str =
    "  - { source: { node: slow, port: out }, target: { node: end, port: result } }\n";

const LIST_TO_ITEM: &str =
    "  - { source: { node: list, port: out }, target: { node: item, port: task } }\n";

/// A Run of `yaml` whose `list` gave `topics`, and whose items ended in this order.
async fn played(yaml: &str, topics: &str, items: &[(i64, &str)]) -> World {
    let w = world();
    seed_frozen(&w, "r1", yaml).await;
    advance_run(&w.runs, "r1").await;
    complete(&w, "list", topics).await;
    settle().await;
    for (n, (item, output)) in items.iter().enumerate() {
        assert!(
            ends(&w).is_empty(),
            "{n} items ended: {:?}",
            kinds(&w, "r1")
        );
        complete_lap(&w, "item", *item, output).await;
        settle().await;
    }
    w
}

/// The Run ended once, `Halted` on `reason`, after its collection.
fn assert_halted(w: &World, reason: &str) {
    let log = kinds(w, "r1");
    let run = state(w, "r1");
    assert_eq!(run.status, RunStatus::Halted, "{log:?}");
    assert_eq!(run.failure_reason.as_deref(), Some(reason), "{log:?}");
    assert_eq!(ends(w), vec![EventKind::RunHalted], "{log:?}");
    let at = |kind| log.iter().position(|k| *k == kind);
    assert!(
        at(EventKind::CollectionDone) < at(EventKind::RunHalted),
        "{log:?}"
    );
    assert!(at(EventKind::CollectionDone).is_some(), "{log:?}");
}

/// The Run, already halted once, halted a second time, on `reason`.
fn assert_halted_again(w: &World, reason: &str) {
    let log = kinds(w, "r1");
    let run = state(w, "r1");
    assert_eq!(run.status, RunStatus::Halted, "{log:?}");
    assert_eq!(run.failure_reason.as_deref(), Some(reason), "{log:?}");
    let halted = EventKind::RunHalted;
    assert_eq!(ends(w), vec![halted.clone(), halted], "{log:?}");
}

/// Retry `node_id`, at its lap `iter` when it is an item.
async fn retry(w: &World, node_id: &str, iter: Option<i64>) {
    let command = RetryNode {
        run_id: "r1".into(),
        node_id: node_id.into(),
        iter,
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, command).await;
    assert_eq!(answer.status(), 200);
    settle().await;
}

/// Retry `list`, which now gives `topics`. Outside a loop, a Retry opens a new lap.
async fn retry_the_list(w: &World, topics: &str) {
    retry(w, "list", None).await;
    let list = &state(w, "r1").nodes["list"];
    assert_eq!((list.iter, &list.status), (2, &NodeStatus::Running));
    complete_lap(w, "list", 2, topics).await;
    settle().await;
}

/// The laps `item` ran, in order, on the list it has now.
fn items_played(w: &World) -> Vec<i64> {
    let run = state(w, "r1");
    let item = run.nodes.get("item").into_iter();
    let mut laps: Vec<i64> = item
        .flat_map(|n| n.iterations.iter().map(|lap| lap.iter))
        .collect();
    laps.sort_unstable();
    laps
}

fn assert_completed(w: &World, case: &str) {
    let log = kinds(w, "r1");
    assert_eq!(ends(w), vec![EventKind::RunCompleted], "{case}: {log:?}");
}

#[tokio::test]
async fn the_reason_reads_the_first_item_whichever_ends_last() {
    let exit = r#", reason: "stop: {verdict} ({node-id} {iter})""#;
    for order in [[ALPHA, BETA], [BETA, ALPHA]] {
        let w = played(&fan(&[exit], ""), TWO_TOPICS, &order).await;
        assert_halted(&w, "stop: ALPHA (item 1)");
    }
}

#[tokio::test]
async fn an_empty_list_halts_with_the_fields_as_written() {
    let w = played(&fan(&[STOP], ""), NO_TOPIC, &[]).await;
    assert_halted(&w, "stop: {verdict}");
}

#[tokio::test]
async fn a_field_the_first_item_did_not_write_is_not_taken_from_another() {
    let w = played(&fan(&[STOP], ""), TWO_TOPICS, &[(1, "done\n"), BETA]).await;
    assert_halted(&w, "stop: {verdict}");
}

#[tokio::test]
async fn an_exit_without_a_reason_completes_the_run() {
    let w = played(&fan(&[""], ""), TWO_TOPICS, &[ALPHA, BETA]).await;
    assert_completed(&w, "no reason");
}

#[tokio::test]
async fn an_exit_with_a_condition_completes_the_run_as_before() {
    let on_fail = ", when: { verdict: { eq: FAIL } }";
    let or_else = ", else: true";
    let with_reason = |exit: &str| format!("{exit}{STOP}");
    for (case, exits) in [
        ("on the `when:`", [&with_reason(on_fail), or_else]),
        ("on the `else:`", [on_fail, &with_reason(or_else)]),
    ] {
        for verdict in ["PASS", "FAIL"] {
            let output = format!("---\nverdict: {verdict}\n---\n");
            let items = [(1, output.as_str()), (2, output.as_str())];
            let w = played(&fan(&exits, ""), TWO_TOPICS, &items).await;
            assert_completed(&w, &format!("reason {case}, all {verdict}"));
        }
    }
}

#[tokio::test]
async fn the_exit_with_a_reason_wins_over_the_one_without() {
    let w = played(&fan(&["", STOP], ""), TWO_TOPICS, &[ALPHA, BETA]).await;
    assert_halted(&w, "stop: ALPHA");
}

#[tokio::test]
async fn the_halt_does_not_wait_for_another_branch_into_end() {
    let yaml = fan(&[STOP], &format!("{START_TO_SLOW}{SLOW_TO_END}"));
    let w = played(&yaml, TWO_TOPICS, &[ALPHA, BETA]).await;
    assert_halted(&w, "stop: ALPHA");
    assert_eq!(state(&w, "r1").nodes["slow"].status, NodeStatus::Stopped);
}

#[tokio::test]
async fn a_run_that_waits_for_its_nodes_halts_after_the_last_one() {
    let yaml = waiting(&fan(&[STOP], START_TO_SLOW));
    for (topics, items, reason) in [
        (TWO_TOPICS, vec![ALPHA, BETA], "stop: ALPHA"),
        (NO_TOPIC, vec![], "stop: {verdict}"),
    ] {
        let w = played(&yaml, topics, &items).await;
        let run = state(&w, "r1");
        assert_eq!(run.status, RunStatus::Running, "{:?}", kinds(&w, "r1"));
        assert_eq!(run.nodes["slow"].status, NodeStatus::Running);

        complete(&w, "slow", "done\n").await;
        settle().await;
        assert_halted(&w, reason);
    }
}

#[tokio::test]
async fn a_retry_of_the_first_item_halts_again_on_what_it_writes() {
    let w = played(&fan(&[STOP], ""), TWO_TOPICS, &[ALPHA, BETA]).await;
    assert_halted(&w, "stop: ALPHA");

    retry(&w, "item", Some(1)).await;
    complete_lap(&w, "item", 1, "---\nverdict: GAMMA\n---\n").await;
    settle().await;

    assert_halted_again(&w, "stop: GAMMA");
}

#[tokio::test]
async fn a_retry_of_the_list_plays_the_new_one_and_halts_on_its_first_item() {
    let w = played(&fan(&[STOP], ""), TWO_TOPICS, &[ALPHA, BETA]).await;
    assert_halted(&w, "stop: ALPHA");

    retry_the_list(&w, THREE_TOPICS).await;
    assert_eq!(items_played(&w), [1, 2, 3], "{:?}", kinds(&w, "r1"));

    for (item, verdict) in [(3, "ZETA"), (1, "GAMMA"), (2, "DELTA")] {
        assert_eq!(ends(&w).len(), 1, "before item {item} ends");
        let output = format!("---\nverdict: {verdict}\n---\n");
        complete_lap(&w, "item", item, &output).await;
        settle().await;
    }
    assert_halted_again(&w, "stop: GAMMA");
}

#[tokio::test]
async fn a_retry_that_empties_the_list_reads_nothing_of_the_items_before() {
    let w = played(&fan(&[STOP], ""), TWO_TOPICS, &[ALPHA, BETA]).await;
    assert_halted(&w, "stop: ALPHA");

    retry_the_list(&w, NO_TOPIC).await;

    assert_halted_again(&w, "stop: {verdict}");
    assert!(items_played(&w).is_empty(), "{:?}", kinds(&w, "r1"));
}

/// `slow` may lead to `item` too: the empty list waits for it, and its other
/// way out is what lets the collection go.
#[tokio::test]
async fn an_empty_list_released_by_a_branch_not_taken_halts() {
    let either = "  - { source: { node: slow, port: out }, target: { node: item, port: task }, when: { verdict: { eq: PASS } } }\n  - { source: { node: slow, port: out }, target: { node: end, port: result }, else: true }\n";
    let yaml = fan(&[STOP], &format!("{START_TO_SLOW}{either}"));
    let w = played(&yaml, NO_TOPIC, &[]).await;
    let log = kinds(&w, "r1");
    assert!(!log.contains(&EventKind::CollectionDone), "{log:?}");
    assert!(ends(&w).is_empty(), "{log:?}");

    complete(&w, "slow", "---\nverdict: FAIL\n---\n").await;
    settle().await;
    assert_halted(&w, "stop: {verdict}");
}

#[tokio::test]
async fn the_reason_of_a_collection_not_played_does_not_count() {
    let on_pass = LIST_TO_ITEM.replace(" }\n", ", when: { verdict: { eq: PASS } } }\n");
    let or_end = "  - { source: { node: list, port: out }, target: { node: end, port: result }, else: true }\n";
    let yaml = fan(&[STOP], "");
    assert!(yaml.contains(LIST_TO_ITEM));
    let yaml = yaml.replace(LIST_TO_ITEM, &format!("{on_pass}{or_end}"));

    let not_taken = "---\ntopics: [one, two]\nverdict: FAIL\n---\n";
    let w = played(&yaml, not_taken, &[]).await;
    assert_completed(&w, "collection not played");
    let log = kinds(&w, "r1");
    assert!(!log.contains(&EventKind::CollectionStarted), "{log:?}");
}
