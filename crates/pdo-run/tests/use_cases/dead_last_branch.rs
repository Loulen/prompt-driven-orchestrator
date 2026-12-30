//! A join starts as soon as its last undecided branch is decided, taken or not:
//! in every order its branches end, whatever stands between them and it.

use pdo_run::application::scheduler::advance::{complete_node, CompletionOrder};
use pdo_run::application::scheduler::stall::{reconcile_run_level_stall, StallPass};
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::RunStatus;

use crate::fakes::*;
use crate::loop_laps::{end, ends_in_the_log, launch, starts, yaml_of, Edge};

/// `left` ends with GO and `right` with NO, in both orders and both completion
/// orders: `join` starts with the last one, at lap 1, and the Run completes
/// without ever waiting.
async fn join_starts_with_the_last_branch(yaml: &str) {
    for sweep_first in [false, true] {
        for ends in [
            [("left", "GO"), ("right", "NO")],
            [("right", "NO"), ("left", "GO")],
        ] {
            let case = format!("{ends:?}, sweep first: {sweep_first}\n{yaml}");
            let w = launch(yaml).await;
            let [(first, its), (last, verdict)] = ends;
            let mut before = end(&w, sweep_first, first, 1, its).await;
            before.retain(|started| started.starts_with("join"));
            assert!(before.is_empty(), "too early: {case}");
            let started = end(&w, sweep_first, last, 1, verdict).await;
            assert_eq!(started, ["join1"], "{case}");

            end(&w, sweep_first, "join", 1, "PASS").await;
            assert_eq!(state(&w, "r1").status, RunStatus::Completed, "{case}");
            assert_eq!(starts(&w).iter().filter(|s| *s == "join1").count(), 1);
            let events = w.store.events.lock().unwrap();
            let waited = events.iter().any(|e| e.kind == EventKind::RunInterrupted);
            assert!(!waited, "{case}");
        }
    }
}

const BESIDE: [Edge; 2] = [("start", "left", ""), ("start", "right", "")];

/// `left` and `right`, launched together, then `rest`.
fn beside(rest: &[Edge], more: &str, loops: &str) -> String {
    let nodes = format!("left, right, join{more}");
    yaml_of(&[&BESIDE[..], rest].concat(), &nodes, loops)
}

const JOIN: [Edge; 3] = [
    ("left", "join", "GO"),
    ("right", "join", "GO"),
    ("join", "end", ""),
];

#[tokio::test]
async fn a_join_fed_by_conditions_alone_starts_when_its_last_branch_is_not_taken() {
    join_starts_with_the_last_branch(&beside(&JOIN, "", "")).await;
}

#[tokio::test]
async fn the_same_when_the_branch_taken_brings_its_required_input() {
    let whole = "id: join, name: join, ";
    let required = "id: join, name: join, inputs: [{ name: left, required: true }], ";
    let yaml = beside(&JOIN, "", "").replace(whole, required);
    assert!(yaml.contains(required));
    join_starts_with_the_last_branch(&yaml).await;
}

/// Both are over in the log before either completion is routed, and the pass at
/// rest comes first.
#[tokio::test]
async fn two_branches_that_end_together_start_their_join_once_and_never_wait() {
    let yaml = beside(&JOIN, "", "");
    for sweep_first in [false, true] {
        for routed in [["left", "right"], ["right", "left"]] {
            let w = launch(&yaml).await;
            ends_in_the_log(&w, "left", 1, "GO").await;
            ends_in_the_log(&w, "right", 1, "NO").await;

            reconcile_run_level_stall(&w.runs, "r1", StallPass::Routed).await;
            for node in routed {
                let order = match sweep_first {
                    true => CompletionOrder::SweepFirst,
                    false => CompletionOrder::CompletionFirst,
                };
                complete_node(&w.runs, "r1", node, order, false).await;
            }

            assert_eq!(starts(&w).last().unwrap(), "join1");
            assert_eq!(starts(&w).len(), 3);
            assert_eq!(state(&w, "r1").status, RunStatus::Running);
        }
    }
}

/// `left`, which feeds `join` too, is downstream of `top`.
#[tokio::test]
async fn a_join_fed_by_a_node_and_the_one_after_it_starts_whatever_the_second_says() {
    let edges = [
        ("start", "top", ""),
        ("top", "left", ""),
        ("top", "join", "GO"),
        ("left", "join", "GO"),
        ("join", "end", ""),
    ];
    let yaml = yaml_of(&edges, "top, left, join", "");
    for sweep_first in [false, true] {
        for (top, left) in [("GO", "NO"), ("NO", "GO")] {
            let w = launch(&yaml).await;
            assert_eq!(end(&w, sweep_first, "top", 1, top).await, ["left1"]);
            assert_eq!(end(&w, sweep_first, "left", 1, left).await, ["join1"]);
        }
    }
}

/// `join` starts the loop both branches lead to.
#[tokio::test]
async fn the_first_node_of_a_loop_starts_when_its_last_branch_is_not_taken() {
    let rest = [
        ("left", "join", "GO"),
        ("right", "join", "GO"),
        ("join", "join", "FAIL"),
        ("join", "end", "PASS"),
    ];
    let looped = "  - { id: l, kind: bounded, members: [join], max_iter: 3 }\n";
    join_starts_with_the_last_branch(&beside(&rest, "", looped)).await;
}

/// `left` is in a loop, left by its verdict or for want of laps.
#[tokio::test]
async fn the_node_after_a_loop_starts_when_its_last_other_branch_is_not_taken() {
    let by_its_verdict = [
        ("left", "left", "FAIL"),
        ("left", "join", "GO"),
        ("right", "join", "GO"),
        ("join", "end", ""),
    ];
    let for_want_of_laps = [
        ("left", "left", "GO"),
        ("left", "join", "PASS"),
        ("right", "join", "GO"),
        ("join", "end", ""),
    ];
    for (rest, max_iter) in [(by_its_verdict, 3), (for_want_of_laps, 1)] {
        let when = "when: { verdict: { eq: PASS } }";
        let at_the_cap = "when: { iter: { gte: 1 } }";
        let looped =
            format!("  - {{ id: l, kind: bounded, members: [left], max_iter: {max_iter} }}\n");
        let yaml = beside(&rest, "", &looped).replace(when, at_the_cap);
        join_starts_with_the_last_branch(&yaml).await;
    }
}

/// `right` would have entered a collection that `join` follows.
#[tokio::test]
async fn the_node_after_a_collection_nobody_entered_starts() {
    let rest = [
        ("left", "join", "GO"),
        ("right", "each", "GO"),
        ("each", "join", ""),
        ("join", "end", ""),
    ];
    let looped = "  - { id: l, kind: collection, members: [each], over: right.items }\n";
    join_starts_with_the_last_branch(&beside(&rest, ", each", looped)).await;
}

/// `left` enters a collection with no item, which leads to `join` at once.
#[tokio::test]
async fn the_node_after_a_collection_starts_when_its_last_other_branch_is_not_taken() {
    let rest = [
        ("left", "each", "GO"),
        ("each", "join", "GO"),
        ("right", "join", "GO"),
        ("join", "end", ""),
    ];
    let looped = "  - { id: l, kind: collection, members: [each], over: items }\n";
    join_starts_with_the_last_branch(&beside(&rest, ", each", looped)).await;
}

/// `right` would have led to `join` through a `switch`, which no session runs and
/// nothing skips.
#[tokio::test]
async fn a_join_starts_when_the_switch_before_it_is_not_reached() {
    let rest = [
        ("left", "join", "GO"),
        ("right", "way", "GO"),
        ("way", "join", ""),
        ("join", "end", ""),
    ];
    let agent = "type: agent, isolated_worktree: false, outputs: [{ name: out }]";
    let switch = "type: switch, inputs: [{ name: in }], outputs: [{ name: default }]";
    let yaml = beside(&rest, ", way", "")
        .replace(
            &format!("name: way, {agent}"),
            &format!("name: way, {switch}"),
        )
        .replace("node: way, port: out", "node: way, port: default")
        .replace("node: way, port: right", "node: way, port: in");
    assert!(yaml.contains(switch));
    join_starts_with_the_last_branch(&yaml).await;
}
