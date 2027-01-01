//! A Run at rest because its user stopped a node names that node as soon as the
//! last other one ends, and only when it holds the Run.

use axum::http::StatusCode;
use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::stop_node::StopNode;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::RunStatus;

use crate::end_race::command;
use crate::fakes::*;
use crate::loop_laps::{end, launch, yaml_of, Edge};

const LOOP: &str = "  - { id: lp, kind: bounded, members: [build, review], max_iter: 3 }\n";

/// `docs` works beside `review`; both lead to `ship`.
const NO_LOOP: [Edge; 5] = [
    ("start", "review", ""),
    ("start", "docs", ""),
    ("review", "ship", "PASS"),
    ("docs", "ship", ""),
    ("ship", "end", ""),
];

/// The loop `build -> review`, and `docs` beside it; both lead to `ship`.
const LOOPED: [Edge; 7] = [
    ("start", "build", ""),
    ("start", "docs", ""),
    ("build", "review", ""),
    ("review", "build", "FAIL"),
    ("review", "ship", "PASS"),
    ("docs", "ship", ""),
    ("ship", "end", ""),
];

async fn stop(w: &World, node: &str) {
    let stop = StopNode {
        run_id: "r1".into(),
        node_id: node.into(),
    };
    let answer = w.runs.stop_node(&Actor::LocalOperator, stop).await;
    assert_eq!(answer.status(), StatusCode::OK);
    settle().await;
}

fn assert_waits(w: &World, said: &str) {
    let run = state(w, "r1");
    let reason = run.awaiting_reason.unwrap_or_default();
    assert_eq!(run.status, RunStatus::AwaitingUser, "{reason}");
    assert!(reason.ends_with(said), "{reason}");
}

#[tokio::test]
async fn a_node_stopped_in_a_lap_is_named_when_another_one_ends_after() {
    for sweep_first in [false, true] {
        let w = launch(&yaml_of(&LOOPED, "build, review, docs, ship", LOOP)).await;
        end(&w, sweep_first, "build", 1, "x").await;
        let lap_2 = end(&w, sweep_first, "review", 1, "FAIL").await;
        assert_eq!(lap_2, ["build2"]);
        stop(&w, "build").await;

        assert!(end(&w, sweep_first, "docs", 1, "x").await.is_empty());

        assert_waits(&w, "blocked behind: build");
        let lower = serde_json::json!(
            { "kind": "set_region_max_iter", "region_id": "lp", "max_iter": 1 }
        );
        command(&w, lower).await;
        assert_waits(&w, "blocked behind: build");
    }
}

#[tokio::test]
async fn a_node_stopped_outside_a_loop_is_named_when_another_one_ends_after() {
    for sweep_first in [false, true] {
        for verdict in ["PASS", "FAIL"] {
            let w = launch(&yaml_of(&NO_LOOP, "review, docs, ship", "")).await;
            stop(&w, "docs").await;

            assert!(end(&w, sweep_first, "review", 1, verdict).await.is_empty());

            assert_waits(&w, "blocked behind: docs");
        }
    }
}

#[tokio::test]
async fn a_retry_of_the_node_named_drives_the_run_to_its_end() {
    let w = launch(&yaml_of(&NO_LOOP, "review, docs, ship", "")).await;
    stop(&w, "docs").await;
    end(&w, false, "review", 1, "PASS").await;
    assert_waits(&w, "blocked behind: docs");

    let retry = RetryNode {
        run_id: "r1".into(),
        node_id: "docs".into(),
        iter: None,
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
    assert_eq!(answer.status(), StatusCode::OK);
    settle().await;

    let lap = state(&w, "r1").nodes["docs"].iter;
    assert_eq!(end(&w, false, "docs", lap, "x").await, ["ship1"]);
    end(&w, false, "ship", 1, "x").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

/// A route forced out of the loop waits for the lap in progress: `ship` still
/// does once that lap is cut short.
#[tokio::test]
async fn a_node_stopped_on_the_way_of_a_forced_route_is_named() {
    let w = launch(&yaml_of(&LOOPED, "build, review, docs, ship", LOOP)).await;
    end(&w, false, "build", 1, "x").await;
    end(&w, false, "review", 1, "FAIL").await;
    let route = serde_json::json!({ "kind": "force_route", "from": "review", "target": "ship" });
    let answer = command(&w, route).await;
    assert_eq!(answer["waits_for"], serde_json::json!(["build", "docs"]));
    stop(&w, "build").await;

    assert!(end(&w, false, "docs", 1, "x").await.is_empty());

    assert_waits(&w, "blocked behind: build");
}

/// `side`, stopped, leads nowhere: what the Run waits for is `rev`.
#[tokio::test]
async fn a_stopped_node_that_holds_nothing_is_not_blamed() {
    let edges = [
        ("start", "side", ""),
        ("start", "work", ""),
        ("work", "rev", ""),
        ("rev", "end", ""),
    ];
    let on_demand = "id: rev, name: rev, on_demand: true, ";
    let yaml = yaml_of(&edges, "side, work, rev", "").replace("id: rev, name: rev, ", on_demand);
    assert!(yaml.contains(on_demand));
    let w = launch(&yaml).await;
    stop(&w, "side").await;

    end(&w, false, "work", 1, "x").await;

    assert_waits(&w, "`rev` starts on demand only: start it to go on");
}

/// `ship` was started by hand without `docs`, stopped since: nothing waits for it.
#[tokio::test]
async fn a_stopped_node_its_follower_did_not_wait_for_is_not_blamed() {
    let edges = [
        ("start", "work", ""),
        ("start", "docs", ""),
        ("work", "ship", ""),
        ("docs", "ship", ""),
        ("ship", "rev", ""),
        ("rev", "end", ""),
    ];
    let on_demand = "id: rev, name: rev, on_demand: true, ";
    let yaml =
        yaml_of(&edges, "work, docs, ship, rev", "").replace("id: rev, name: rev, ", on_demand);
    let w = launch(&yaml).await;
    end(&w, false, "work", 1, "x").await;
    let mut started = event("r1", EventKind::NodeStarted, Some("ship"));
    started.iter = Some(1);
    w.runs.append_event().execute(&started).await.unwrap();
    stop(&w, "docs").await;

    end(&w, false, "ship", 1, "x").await;

    assert_waits(&w, "`rev` starts on demand only: start it to go on");
}

/// `Start` leads to `End`, which waits for every node the Run launched.
#[tokio::test]
async fn a_node_stopped_beside_a_start_that_leads_to_end_is_named() {
    let edges = [
        ("start", "end", ""),
        ("start", "side", ""),
        ("start", "work", ""),
    ];
    let w = launch(&yaml_of(&edges, "side, work", "")).await;
    stop(&w, "side").await;

    end(&w, false, "work", 1, "x").await;

    assert_waits(&w, "blocked behind: side");
}
