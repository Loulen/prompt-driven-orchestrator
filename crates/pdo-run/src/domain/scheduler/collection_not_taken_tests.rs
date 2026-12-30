//! A convergence fed by a collection whose branch is not taken (CORE-722): it
//! does not wait for a barrier that never fires, and still waits for one that can.

use super::convergence_tests::{node, pipeline, state, verdict, DONE};
use super::*;
use crate::domain::graph_resolver::ready_nodes;
use crate::domain::state::{NodeState, NodeStatus};

fn starts_summarizer(actions: &[SchedulerAction]) -> bool {
    actions
        .iter()
        .any(|a| matches!(a, SchedulerAction::Spawn { node_id, .. } if node_id == "summarizer"))
}

/// The collection never fanned out, `itemizer` in the given state: does the
/// PASS of the reviewer start summarizer, and does the sweep?
fn started_without_the_collection(itemizer: Option<NodeState>) -> (bool, bool) {
    let mut s = state(1, &[(1, DONE)], &[(1, DONE)]);
    s.collection_states.clear();
    s.nodes.remove("itemizer");
    if let Some(itemizer) = itemizer {
        s.nodes.insert("itemizer".into(), itemizer);
    }
    let routed = evaluate_outgoing_edges_full(
        &pipeline(),
        &s,
        "reviewer",
        &HashMap::new(),
        &verdict("PASS")["reviewer"],
        &verdict("PASS"),
    );
    // The sweep starts no node whose every plain feeder is pruned.
    s.nodes
        .insert("fallback".into(), node("fallback", &[(1, DONE)]));
    let swept = ready_nodes(&pipeline(), &s).contains(&"summarizer".to_string());
    (starts_summarizer(&routed), swept)
}

#[test]
fn a_collection_whose_branch_is_not_taken_holds_nothing() {
    let mut pruned = node("itemizer", &[(1, NodeStatus::Skipped)]);
    pruned.pruned = true;
    assert_eq!(started_without_the_collection(Some(pruned)), (true, true));
}

#[test]
fn a_collection_not_decided_yet_still_holds_the_convergence() {
    for itemizer in [None, Some(node("itemizer", &[(1, NodeStatus::Running)]))] {
        assert_eq!(started_without_the_collection(itemizer), (false, false));
    }
}

#[test]
fn a_collection_with_a_lap_left_holds_the_convergence_even_pruned() {
    let mut s = state(1, &[(1, DONE)], &[(1, DONE)]);
    let mut itemizer = node("itemizer", &[(1, DONE)]);
    itemizer.pruned = true;
    s.nodes.insert("itemizer".into(), itemizer);
    let fm = verdict("PASS");
    let routed = evaluate_outgoing_edges_full(
        &pipeline(),
        &s,
        "reviewer",
        &HashMap::new(),
        &fm["reviewer"],
        &fm,
    );
    assert!(!starts_summarizer(&routed), "{routed:?}");
}
