//! A legacy `type: loop` node opens when an edge into its `in` port fired, never
//! because the node before it ended.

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
async fn a_skipped_node_opens_no_loop_node() {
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
        assert_eq!(end(&w, sweep_first, "slow", 1, "GO").await, ["work1"]);
        assert_eq!(state(&w, "r1").nodes["prep"].status, NodeStatus::Skipped);
        assert_eq!(count(&w, EventKind::LoopIterStarted), 0);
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

    let retry = RetryNode {
        run_id: "r1".into(),
        node_id: "route".into(),
        iter: None,
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
    assert_eq!(answer.status(), 200);
    settle().await;
    let route = state(&w, "r1").nodes["route"].iter;
    assert_eq!(end(&w, false, "route", route, "GO").await, ["work1"]);
    assert_eq!(end(&w, false, "work", 1, "x").await, ["ship1"]);
}

/// The two orders of ending: `slow` alone starts `work`, whose `break` reaches a
/// loop nobody opened. `ship` waits for `work`, not for that loop.
#[tokio::test]
async fn a_body_started_from_outside_a_closed_loop_node_does_not_hold_what_follows() {
    for sweep_first in [false, true] {
        for ends in [
            [("route", "SKIP"), ("slow", "GO")],
            [("slow", "GO"), ("route", "SKIP")],
        ] {
            let case = format!("{ends:?}, sweep first: {sweep_first}");
            let w = launch(BODY_FED_FROM_OUTSIDE).await;
            for (node, verdict) in ends {
                end(&w, sweep_first, node, 1, verdict).await;
            }
            assert_eq!(starts(&w), ["route1", "slow1", "work1"], "{case}");

            let started = end(&w, sweep_first, "work", 1, "x").await;
            assert_eq!(started, ["ship1"], "{case}");
            assert_eq!(count(&w, EventKind::LoopIterStarted), 0, "{case}");
            end(&w, sweep_first, "ship", 1, "x").await;
            assert_eq!(state(&w, "r1").status, RunStatus::Completed, "{case}");
        }
    }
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
