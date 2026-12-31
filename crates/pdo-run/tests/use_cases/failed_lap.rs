//! A node of a loop that failed, or was stopped, holds its lap open: a Retry
//! takes it up again. Whatever command comes meanwhile, the Run waits for its
//! user because of that node, and nothing after the loop is given up.

use axum::http::StatusCode;
use pdo_kernel::Actor;
use pdo_run::application::fail_node::FailNode;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::scheduler::stall::{reconcile_run_level_stall, StallPass};
use pdo_run::application::stop_node::StopNode;
use pdo_run::domain::run_stall::SPAWN_STALL_GRACE_SECS;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::end_race::command;
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};

/// `build -> review`, back on a FAIL, left for `ship` on a PASS.
const EDGES: [Edge; 5] = [
    ("start", "build", ""),
    ("build", "review", ""),
    ("review", "build", "FAIL"),
    ("review", "ship", "PASS"),
    ("ship", "end", ""),
];
/// The same, left for `End`.
const TO_END: [Edge; 4] = [
    ("start", "build", ""),
    ("build", "review", ""),
    ("review", "build", "FAIL"),
    ("review", "end", "PASS"),
];
const LOOP: &str = "  - { id: lp, kind: bounded, members: [build, review], max_iter: 3 }\n";

fn cap(laps: i64) -> serde_json::Value {
    serde_json::json!({ "kind": "set_region_max_iter", "region_id": "lp", "max_iter": laps })
}

#[derive(Clone, Copy, Debug)]
enum Undone {
    Failed,
    Stopped,
}

/// The loop on lap 2, asked by a FAIL of `review`, and `build` cut short in it.
async fn cut_short(edges: &[Edge], nodes: &str, how: Undone) -> World {
    let w = launch(&yaml_of(edges, nodes, LOOP)).await;
    end(&w, false, "build", 1, "x").await;
    assert_eq!(end(&w, false, "review", 1, "FAIL").await, ["build2"]);
    match how {
        Undone::Failed => fail(&w, "build").await,
        Undone::Stopped => {
            let stop = StopNode {
                run_id: "r1".into(),
                node_id: "build".into(),
            };
            let answer = w.runs.stop_node(&Actor::LocalOperator, stop).await;
            assert_eq!(answer.status(), StatusCode::OK);
        }
    }
    settle().await;
    w
}

/// `node` fails its lap 2.
async fn fail(w: &World, node: &str) {
    let fail = FailNode {
        run_id: "r1".into(),
        node_id: node.into(),
        iter: Some(2),
        reason: "boom".into(),
    };
    let answer = w.runs.fail_node(&Actor::LocalOperator, fail).await;
    assert_eq!(answer.status(), StatusCode::OK);
    settle().await;
}

/// The Run waits for its user because of `build`, as when it failed, or as the
/// sweep says of a Run nothing drives on.
fn assert_waits_for_build(w: &World, how: Undone) {
    let run = state(w, "r1");
    let reason = run.awaiting_reason.clone().unwrap_or_default();
    assert_eq!(run.status, RunStatus::AwaitingUser, "{how:?} {reason}");
    let said = match how {
        Undone::Failed => "node build failed (awaiting your confirmation): boom",
        Undone::Stopped => "blocked behind: build",
    };
    assert!(reason.ends_with(said), "{how:?} {reason}");
    assert_untouched(w, how);
}

/// `build` is as it ended, and what follows the loop was not given up.
fn assert_untouched(w: &World, how: Undone) {
    assert_eq!(starts(w), ["build1", "review1", "build2"], "{how:?}");
    let run = state(w, "r1");
    let status = match how {
        Undone::Failed => NodeStatus::Failed,
        Undone::Stopped => NodeStatus::Stopped,
    };
    assert_eq!(run.node_status("build"), Some(&status));
    assert_eq!(run.node_status("ship"), None, "{how:?} not skipped");
}

/// The sweep, once nothing has moved for longer than it leaves to a loop.
async fn sweep_later(w: &World) {
    let long_ago = chrono::Utc::now() - chrono::Duration::seconds(SPAWN_STALL_GRACE_SECS + 1);
    for event in w.store.events.lock().unwrap().iter_mut() {
        event.ts = long_ago.to_rfc3339();
    }
    reconcile_run_level_stall(&w.runs, "r1", StallPass::Live).await;
}

#[tokio::test]
async fn a_cap_changed_after_a_node_of_the_lap_failed_still_names_that_node() {
    a_new_cap_changes_nothing(Undone::Failed).await;
}

#[tokio::test]
async fn a_cap_changed_after_a_node_of_the_lap_was_stopped_still_names_that_node() {
    a_new_cap_changes_nothing(Undone::Stopped).await;
}

async fn a_new_cap_changes_nothing(how: Undone) {
    let caps = [
        cap(1),
        cap(2),
        cap(3),
        serde_json::json!({ "kind": "bump_region", "region_id": "lp", "additional_iter": 1 }),
        serde_json::json!({ "kind": "set_region_max_cost", "region_id": "lp", "max_cost_usd": 5 }),
    ];
    for (edges, nodes) in [
        (&EDGES[..], "build, review, ship"),
        (&TO_END[..], "build, review"),
    ] {
        for cap in &caps {
            let w = cut_short(edges, nodes, how).await;

            command(&w, cap.clone()).await;

            assert!(!state(&w, "r1").is_parked_by_routing(), "{how:?} {cap}");
            assert_untouched(&w, how);
            sweep_later(&w).await;
            assert_waits_for_build(&w, how);
            // Again, on the Run that waits now.
            command(&w, cap.clone()).await;
            assert_waits_for_build(&w, how);
        }
    }
}

#[tokio::test]
async fn a_retry_takes_the_lap_up_again_after_a_cap_changed() {
    for how in [Undone::Failed, Undone::Stopped] {
        for laps in [1, 3] {
            let w = cut_short(&EDGES, "build, review, ship", how).await;
            command(&w, cap(laps)).await;

            let retry = RetryNode {
                run_id: "r1".into(),
                node_id: "build".into(),
                iter: None,
            };
            let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
            assert_eq!(answer.status(), StatusCode::OK);
            settle().await;

            let lap = state(&w, "r1").nodes["build"].iter;
            let review = end(&w, false, "build", lap, "x").await;
            assert_eq!(review, [format!("review{lap}")], "{how:?} {laps}");
            assert_eq!(end(&w, false, "review", lap, "PASS").await, ["ship1"]);
        }
    }
}

/// `docs`, beside the loop, leads to `ship` too: it does not start it without
/// the loop, which a Retry of `build` takes up again.
#[tokio::test]
async fn a_node_after_the_loop_waits_for_the_lap_cut_short() {
    let mut edges = EDGES.to_vec();
    edges.extend([("start", "docs", ""), ("docs", "ship", "")]);
    for how in [Undone::Failed, Undone::Stopped] {
        for sweep_first in [false, true] {
            let w = cut_short(&edges, "build, review, docs, ship", how).await;

            let started = end(&w, sweep_first, "docs", 1, "x").await;

            assert!(started.is_empty(), "{how:?} {started:?}");
            assert_eq!(state(&w, "r1").node_status("ship"), None, "{how:?}");
        }
    }
}

/// The node that failed is neither the first of the loop nor the one that leaves it.
#[tokio::test]
async fn a_node_that_fails_in_the_middle_of_a_lap_is_named_too() {
    let edges = [
        ("start", "build", ""),
        ("build", "check", ""),
        ("check", "review", ""),
        ("review", "build", "FAIL"),
        ("review", "ship", "PASS"),
        ("ship", "end", ""),
    ];
    let looped = LOOP.replace("build, review", "build, check, review");
    let w = launch(&yaml_of(&edges, "build, check, review, ship", &looped)).await;
    for (node, verdict) in [("build", "x"), ("check", "x"), ("review", "FAIL")] {
        end(&w, false, node, 1, verdict).await;
    }
    assert_eq!(end(&w, false, "build", 2, "x").await, ["check2"]);
    fail(&w, "check").await;
    let set =
        serde_json::json!({ "kind": "set_region_max_iter", "region_id": "lp", "max_iter": 1 });

    command(&w, cap(1)).await;

    let run = state(&w, "r1");
    let reason = run.awaiting_reason.unwrap_or_default();
    assert!(reason.contains("node check failed"), "{reason}");
    assert!(!run.nodes.contains_key("ship"), "not skipped");
}
