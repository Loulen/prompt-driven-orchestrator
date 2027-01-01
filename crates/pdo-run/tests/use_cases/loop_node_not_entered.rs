//! A legacy `type: loop` node opens when an edge into its `in` port fired, never
//! because the node before it ended, or when another branch starts its body.

use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::fakes::*;
use crate::loop_laps::{end, launch, starts};

/// `route` enters the loop `lp` on GO, or goes to `ship` on SKIP; `slow` leads
/// into the body of the loop too, on GO.
const BODY_FED_FROM_OUTSIDE: &str = r#"name: loop-node-behind-a-condition
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: route, name: Route, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: slow, name: Slow, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: lp, name: Lp, type: loop, max_iter: 2, inputs: [{ name: in }, { name: break }], outputs: [{ name: body }, { name: done }] }
  - { id: work, name: Work, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: ship, name: Ship, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: route, port: in } }
  - { source: { node: start, port: user_prompt }, target: { node: slow, port: in } }
  - { source: { node: route, port: out }, target: { node: lp, port: in }, when: { verdict: { eq: GO } } }
  - { source: { node: route, port: out }, target: { node: ship, port: route }, when: { verdict: { eq: SKIP } } }
  - { source: { node: lp, port: body }, target: { node: work, port: body } }
  - { source: { node: slow, port: out }, target: { node: work, port: slow }, when: { verdict: { eq: GO } } }
  - { source: { node: work, port: out }, target: { node: lp, port: break } }
  - { source: { node: lp, port: done }, target: { node: ship, port: done } }
  - { source: { node: ship, port: out }, target: { node: end, port: result } }
"#;

const NOTHING: [&str; 0] = [];

fn count(w: &World, kind: EventKind) -> usize {
    let events = w.store.events.lock().unwrap();
    events.iter().filter(|e| e.kind == kind).count()
}

async fn retry(w: &World, node: &str) {
    let retry = RetryNode {
        run_id: "r1".into(),
        node_id: node.into(),
        iter: None,
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
    assert_eq!(answer.status(), 200);
    settle().await;
}

#[tokio::test]
async fn a_loop_node_whose_branch_is_not_taken_stays_closed_and_its_body_waits() {
    for sweep_first in [false, true] {
        for verdict in ["NONE", "SKIP"] {
            for ends in [
                [("route", verdict), ("slow", "NO")],
                [("slow", "NO"), ("route", verdict)],
            ] {
                let case = format!("{ends:?}, sweep first: {sweep_first}");
                let w = launch(BODY_FED_FROM_OUTSIDE).await;
                assert_eq!(starts(&w), ["route1", "slow1"], "{case}");
                let [(first, its), (last, other)] = ends;
                assert_eq!(end(&w, sweep_first, first, 1, its).await, NOTHING, "{case}");

                let started = end(&w, sweep_first, last, 1, other).await;

                let run = state(&w, "r1");
                assert_eq!(count(&w, EventKind::LoopIterStarted), 0, "{case}");
                assert_eq!(run.nodes["work"].status, NodeStatus::Skipped, "{case}");
                if verdict == "NONE" {
                    assert_eq!(started, NOTHING, "{case}");
                    assert_eq!(run.status, RunStatus::AwaitingUser, "{case}");
                    assert_eq!(count(&w, EventKind::RunInterrupted), 1, "{case}");
                    continue;
                }
                assert_eq!(started, ["ship1"], "{case}");
                end(&w, sweep_first, "ship", 1, "x").await;
                assert_eq!(state(&w, "r1").status, RunStatus::Completed, "{case}");
            }
        }
    }
}

/// `prep`, skipped, stands between `route` and the loop.
#[tokio::test]
async fn a_skipped_node_opens_no_loop_node_but_its_body_does() {
    let prep = "  - { id: prep, name: Prep, type: agent, isolated_worktree: false, outputs: [{ name: out }] }\nedges:\n  - { source: { node: prep, port: out }, target: { node: lp, port: in } }\n";
    let yaml = BODY_FED_FROM_OUTSIDE
        .replace(
            "target: { node: lp, port: in }",
            "target: { node: prep, port: in }",
        )
        .replace("edges:\n", prep);
    for sweep_first in [false, true] {
        let w = launch(&yaml).await;
        assert_eq!(end(&w, sweep_first, "route", 1, "SKIP").await, NOTHING);
        assert_eq!(state(&w, "r1").nodes["prep"].status, NodeStatus::Skipped);
        assert_eq!(count(&w, EventKind::LoopIterStarted), 0);
        assert_eq!(end(&w, sweep_first, "slow", 1, "GO").await, ["work1"]);
        assert_eq!(end(&w, sweep_first, "work", 1, "x").await, ["ship1"]);
    }
}

/// `route` answers NONE, and GO once retried: the loop opens then.
#[tokio::test]
async fn a_loop_node_left_closed_opens_when_a_retry_takes_its_branch() {
    let w = launch(BODY_FED_FROM_OUTSIDE).await;
    end(&w, false, "slow", 1, "NO").await;
    end(&w, false, "route", 1, "NONE").await;
    assert_eq!(state(&w, "r1").status, RunStatus::AwaitingUser);

    retry(&w, "route").await;
    let route = state(&w, "r1").nodes["route"].iter;
    assert_eq!(end(&w, false, "route", route, "GO").await, ["work1"]);
    assert_eq!(end(&w, false, "work", 1, "x").await, ["ship1"]);
}

/// The four ways to start the body from `slow` alone: `route` leads elsewhere or
/// nowhere, and ends first or last.
const ENTERED_BY_THE_BODY: [[(&str, &str); 2]; 4] = [
    [("route", "SKIP"), ("slow", "GO")],
    [("slow", "GO"), ("route", "SKIP")],
    [("route", "NONE"), ("slow", "GO")],
    [("slow", "GO"), ("route", "NONE")],
];

/// `slow` alone starts `work`: the loop is entered at lap 1, its `break` counts,
/// and `ship` waits for its `done`.
#[tokio::test]
async fn a_body_started_from_outside_enters_its_closed_loop_node() {
    for sweep_first in [false, true] {
        for ends in ENTERED_BY_THE_BODY {
            let case = format!("{ends:?}, sweep first: {sweep_first}");
            let w = launch(BODY_FED_FROM_OUTSIDE).await;
            for (node, verdict) in ends {
                assert_eq!(count(&w, EventKind::LoopIterStarted), 0, "{case}");
                end(&w, sweep_first, node, 1, verdict).await;
            }
            assert_eq!(starts(&w), ["route1", "slow1", "work1"], "{case}");
            assert_eq!(state(&w, "r1").loop_states["lp"].current_iter, 1, "{case}");

            let started = end(&w, sweep_first, "work", 1, "x").await;
            assert_eq!(started, ["ship1"], "{case}");
            end(&w, sweep_first, "ship", 1, "x").await;
            assert_eq!(state(&w, "r1").status, RunStatus::Completed, "{case}");
            assert_eq!(count(&w, EventKind::LoopIterStarted), 1, "{case}");
            assert_eq!(count(&w, EventKind::RunInterrupted), 0, "{case}");
        }
    }
}

/// `check` ends the loop on PASS only, three laps at most.
fn with_a_check() -> String {
    let check = "  - { id: check, name: Check, type: agent, isolated_worktree: false, outputs: [{ name: out }] }\nedges:\n  - { source: { node: work, port: out }, target: { node: check, port: work } }\n";
    let out = "{ source: { node: work, port: out }, target: { node: lp, port: break } }";
    assert!(BODY_FED_FROM_OUTSIDE.contains(out));
    BODY_FED_FROM_OUTSIDE
        .replace(out, "{ source: { node: check, port: out }, target: { node: lp, port: break }, when: { verdict: { eq: PASS } } }")
        .replace("max_iter: 2", "max_iter: 3")
        .replace("edges:\n", check)
}

#[tokio::test]
async fn a_loop_node_entered_by_its_body_plays_its_laps_before_what_follows() {
    for sweep_first in [false, true] {
        for ends in ENTERED_BY_THE_BODY {
            for passes_at in [1, 2, 3, 4] {
                let case = format!("{ends:?}, PASS at {passes_at}, sweep first: {sweep_first}");
                let w = launch(&with_a_check()).await;
                for (node, verdict) in ends {
                    end(&w, sweep_first, node, 1, verdict).await;
                }
                for lap in 1..=passes_at.min(3) {
                    let is_last = lap == passes_at.min(3);
                    let check = format!("check{lap}");
                    assert_eq!(
                        end(&w, sweep_first, "work", lap, "x").await,
                        [check],
                        "{case}"
                    );
                    let verdict = if lap == passes_at { "PASS" } else { "FAIL" };
                    let next = if is_last {
                        "ship1".into()
                    } else {
                        format!("work{}", lap + 1)
                    };
                    let started = end(&w, sweep_first, "check", lap, verdict).await;
                    assert_eq!(started, [next], "{case}");
                }
                end(&w, sweep_first, "ship", 1, "x").await;
                assert_eq!(state(&w, "r1").status, RunStatus::Completed, "{case}");
                assert_eq!(count(&w, EventKind::RunInterrupted), 0, "{case}");
            }
        }
    }
}

/// `other` is a second entry of the body, which `slow` does not feed: skipped at
/// lap 1, it does not hold the lap.
#[tokio::test]
async fn a_second_entry_of_the_body_is_skipped_when_another_branch_starts_the_first() {
    let other = "  - { id: other, name: Other, type: agent, isolated_worktree: false, outputs: [{ name: out }] }\nedges:\n  - { source: { node: lp, port: body }, target: { node: other, port: body } }\n  - { source: { node: other, port: out }, target: { node: check, port: other } }\n";
    let yaml = with_a_check().replace("edges:\n", other);
    for sweep_first in [false, true] {
        let w = launch(&yaml).await;
        end(&w, sweep_first, "route", 1, "SKIP").await;
        assert_eq!(end(&w, sweep_first, "slow", 1, "GO").await, ["work1"]);
        assert_eq!(state(&w, "r1").nodes["other"].status, NodeStatus::Skipped);
        assert_eq!(end(&w, sweep_first, "work", 1, "x").await, ["check1"]);
        let lap_2 = end(&w, sweep_first, "check", 1, "FAIL").await;
        assert_eq!(lap_2, ["other2", "work2"]);
        end(&w, sweep_first, "work", 2, "x").await;
        end(&w, sweep_first, "other", 2, "x").await;
        assert_eq!(end(&w, sweep_first, "check", 2, "PASS").await, ["ship1"]);
    }
}

/// `report`, which `work` feeds but which does not lead back to the loop, is
/// after it: starting it opens nothing.
#[tokio::test]
async fn a_node_beside_the_loop_node_does_not_enter_it() {
    let report = "  - { id: report, name: Report, type: agent, isolated_worktree: false, outputs: [{ name: out }] }\nedges:\n  - { source: { node: work, port: out }, target: { node: report, port: work } }\n  - { source: { node: route, port: out }, target: { node: report, port: route }, when: { verdict: { eq: SKIP } } }\n";
    let yaml = BODY_FED_FROM_OUTSIDE.replace("edges:\n", report);
    for sweep_first in [false, true] {
        let w = launch(&yaml).await;
        end(&w, sweep_first, "slow", 1, "NO").await;
        let started = end(&w, sweep_first, "route", 1, "SKIP").await;
        assert_eq!(started, ["report1", "ship1"]);
        end(&w, sweep_first, "report", 1, "x").await;
        end(&w, sweep_first, "ship", 1, "x").await;
        assert_eq!(count(&w, EventKind::LoopIterStarted), 0);
        assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    }
}

/// `work`, skipped with its loop, is retried by hand: it enters the loop.
#[tokio::test]
async fn a_retry_of_a_skipped_body_node_enters_the_loop_node() {
    let w = launch(&with_a_check()).await;
    end(&w, false, "slow", 1, "NO").await;
    end(&w, false, "route", 1, "NONE").await;
    assert_eq!(state(&w, "r1").nodes["work"].status, NodeStatus::Skipped);
    retry(&w, "work").await;
    assert_eq!(end(&w, false, "work", 1, "x").await, ["check1"]);
    assert_eq!(end(&w, false, "check", 1, "FAIL").await, ["work2"]);
    assert_eq!(end(&w, false, "work", 2, "x").await, ["check2"]);
    assert_eq!(end(&w, false, "check", 2, "PASS").await, ["ship1"]);
}

#[tokio::test]
async fn a_loop_node_whose_branch_is_taken_opens_once_and_leads_to_what_follows() {
    for sweep_first in [false, true] {
        let w = launch(BODY_FED_FROM_OUTSIDE).await;
        end(&w, sweep_first, "slow", 1, "NO").await;
        assert_eq!(end(&w, sweep_first, "route", 1, "GO").await, ["work1"]);
        assert_eq!(end(&w, sweep_first, "work", 1, "x").await, ["ship1"]);
        end(&w, sweep_first, "ship", 1, "x").await;
        assert_eq!(state(&w, "r1").status, RunStatus::Completed);
        assert_eq!(starts(&w), ["route1", "slow1", "work1", "ship1"]);
    }
}

/// `work` has no other way in: nothing opens the loop, not even in the log.
#[tokio::test]
async fn a_loop_node_alone_before_its_body_leaves_no_lap_when_it_is_not_entered() {
    let yaml = BODY_FED_FROM_OUTSIDE.replace(
        "target: { node: work, port: slow }",
        "target: { node: ship, port: slow }",
    );
    assert_ne!(yaml, BODY_FED_FROM_OUTSIDE);
    for sweep_first in [false, true] {
        let w = launch(&yaml).await;
        end(&w, sweep_first, "slow", 1, "NO").await;
        assert_eq!(end(&w, sweep_first, "route", 1, "SKIP").await, ["ship1"]);
        assert_eq!(count(&w, EventKind::LoopIterStarted), 0);
        assert_eq!(state(&w, "r1").nodes["work"].status, NodeStatus::Skipped);
    }
}
