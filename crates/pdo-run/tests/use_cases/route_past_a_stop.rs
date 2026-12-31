//! A route forced in a Run at rest behind a node its user stopped: the node stays
//! stopped, the answer names it, and the Run waits for its user at once. Only what
//! the route itself starts, or what a cancel stopped, runs again.

use axum::http::StatusCode;
use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::stop_node::StopNode;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::end_race::{cancel_run, command};
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};

const LOOP: &str = "  - { id: lp, kind: bounded, members: [build, review], max_iter: 3 }\n";

/// `docs` works beside `review`; both lead to `ship`.
const SHIP: [Edge; 5] = [
    ("start", "review", ""),
    ("start", "docs", ""),
    ("review", "ship", "PASS"),
    ("docs", "ship", ""),
    ("ship", "end", ""),
];

const NOTHING: [&str; 0] = [];

fn route(target: &str) -> serde_json::Value {
    serde_json::json!({ "kind": "force_route", "from": "review", "target": target })
}

async fn stop(w: &World, node: &str) {
    let stop = StopNode {
        run_id: "r1".into(),
        node_id: node.into(),
    };
    let answer = w.runs.stop_node(&Actor::LocalOperator, stop).await;
    assert_eq!(answer.status(), StatusCode::OK);
    settle().await;
}

async fn retry(w: &World, node: &str) -> i64 {
    let retry = RetryNode {
        run_id: "r1".into(),
        node_id: node.into(),
        iter: None,
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
    assert_eq!(answer.status(), StatusCode::OK);
    settle().await;
    state(w, "r1").nodes[node].iter
}

/// The Run waits for its user behind `node`, still stopped.
fn assert_held_by(w: &World, node: &str) {
    let run = state(w, "r1");
    let reason = run.awaiting_reason.clone().unwrap_or_default();
    assert_eq!(run.status, RunStatus::AwaitingUser, "{reason}");
    let said = format!("blocked behind: {node}");
    assert!(reason.ends_with(&said), "{reason}");
    assert_eq!(run.node_status(node), Some(&NodeStatus::Stopped));
}

#[tokio::test]
async fn a_route_to_a_node_waits_for_the_stopped_one_and_says_so() {
    let w = launch(&yaml_of(&SHIP, "review, docs, ship", "")).await;
    stop(&w, "docs").await;
    end(&w, false, "review", 1, "FAIL").await;
    assert_held_by(&w, "docs");

    // The second time changes nothing either.
    for _ in 0..2 {
        let answer = command(&w, route("ship")).await;
        assert_eq!(answer["waits_for"], serde_json::json!(["docs"]), "{answer}");
        assert_held_by(&w, "docs");
    }

    let lap = retry(&w, "docs").await;
    assert_eq!(end(&w, false, "docs", lap, "x").await, ["ship1"]);
    end(&w, false, "ship", 1, "x").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

#[tokio::test]
async fn a_route_to_end_waits_for_the_stopped_node_and_says_so() {
    let edges = [
        ("start", "review", ""),
        ("start", "docs", ""),
        ("review", "end", "PASS"),
        ("docs", "end", ""),
    ];
    let w = launch(&yaml_of(&edges, "review, docs", "")).await;
    stop(&w, "docs").await;
    end(&w, false, "review", 1, "FAIL").await;

    let answer = command(&w, route("end")).await;

    assert_eq!(answer["waits_for"], serde_json::json!(["docs"]), "{answer}");
    assert_held_by(&w, "docs");
    let lap = retry(&w, "docs").await;
    end(&w, false, "docs", lap, "x").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

#[tokio::test]
async fn a_route_out_of_a_loop_waits_for_the_node_stopped_in_its_lap() {
    let edges = [
        ("start", "build", ""),
        ("start", "docs", ""),
        ("build", "review", ""),
        ("review", "build", "FAIL"),
        ("review", "ship", "PASS"),
        ("docs", "ship", ""),
        ("ship", "end", ""),
    ];
    let w = launch(&yaml_of(&edges, "build, review, docs, ship", LOOP)).await;
    end(&w, false, "build", 1, "x").await;
    assert_eq!(end(&w, false, "review", 1, "FAIL").await, ["build2"]);
    stop(&w, "build").await;
    end(&w, false, "docs", 1, "x").await;
    assert_held_by(&w, "build");

    let answer = command(&w, route("ship")).await;

    assert_eq!(
        answer["waits_for"],
        serde_json::json!(["build"]),
        "{answer}"
    );
    assert_held_by(&w, "build");
    let lap = retry(&w, "build").await;
    assert_eq!(end(&w, false, "build", lap, "x").await, ["review2"]);
    assert_eq!(end(&w, false, "review", 2, "PASS").await, ["ship1"]);
    end(&w, false, "ship", 1, "x").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

/// `work`, done, leads to `docs`: the command does not fire that edge again.
#[tokio::test]
async fn a_stopped_node_is_not_started_again_by_the_node_before_it() {
    let edges = [
        ("start", "review", ""),
        ("start", "work", ""),
        ("work", "docs", ""),
        ("review", "ship", "PASS"),
        ("docs", "ship", ""),
        ("ship", "end", ""),
    ];
    let w = launch(&yaml_of(&edges, "review, work, docs, ship", "")).await;
    assert_eq!(end(&w, false, "work", 1, "x").await, ["docs1"]);
    stop(&w, "docs").await;
    end(&w, false, "review", 1, "FAIL").await;

    let answer = command(&w, route("ship")).await;

    assert_eq!(answer["waits_for"], serde_json::json!(["docs"]), "{answer}");
    assert_held_by(&w, "docs");
}

/// `docs`, stopped, does not lead to `ship`: the route starts it.
#[tokio::test]
async fn a_stopped_node_that_does_not_lead_to_the_target_holds_nothing() {
    let edges = [
        ("start", "review", ""),
        ("start", "docs", ""),
        ("review", "ship", "PASS"),
        ("ship", "end", ""),
    ];
    let w = launch(&yaml_of(&edges, "review, docs, ship", "")).await;
    stop(&w, "docs").await;
    end(&w, false, "review", 1, "FAIL").await;

    let answer = command(&w, route("ship")).await;

    assert_eq!(answer["spawned"][0]["node_id"], "ship", "{answer}");
    let docs = state(&w, "r1").node_status("docs").cloned();
    assert_eq!(docs, Some(NodeStatus::Stopped));
    end(&w, false, "ship", 1, "x").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

/// The route asks for its target: stopped, it starts again.
#[tokio::test]
async fn a_route_to_the_stopped_node_starts_it_again() {
    let w = launch(&yaml_of(&SHIP, "review, docs, ship", "")).await;
    end(&w, false, "docs", 1, "x").await;
    assert_eq!(end(&w, false, "review", 1, "PASS").await, ["ship1"]);
    stop(&w, "ship").await;

    let answer = command(&w, route("ship")).await;

    assert_eq!(answer["spawned"][0]["node_id"], "ship", "{answer}");
    end(&w, false, "ship", 1, "x").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

/// A cancel stops whatever is at work: a route that takes the Run up again starts
/// it again, as a reopen does.
#[tokio::test]
async fn a_route_in_a_cancelled_run_starts_again_what_the_cancel_stopped() {
    let w = launch(&yaml_of(&SHIP, "review, docs, ship", "")).await;
    end(&w, false, "review", 1, "FAIL").await;
    command(&w, cancel_run()).await;
    let docs = state(&w, "r1").node_status("docs").cloned();
    assert_eq!(docs, Some(NodeStatus::Stopped));

    command(&w, route("ship")).await;

    assert_eq!(state(&w, "r1").status, RunStatus::Running);
    assert_eq!(starts(&w), ["review1", "docs1", "docs1"]);
    assert_eq!(end(&w, false, "docs", 1, "x").await, ["ship1"]);
}

/// An incident cut `docs`: the Run keeps its reason, until a Retry.
#[tokio::test]
async fn a_route_waits_for_a_node_an_incident_cut() {
    let w = launch(&yaml_of(&SHIP, "review, docs, ship", "")).await;
    let mut cut = event("r1", EventKind::NodeInterrupted, Some("docs"));
    cut.iter = Some(1);
    cut.payload = Some(serde_json::json!({ "reason": "session_died: gone" }));
    w.runs.append_event().execute(&cut).await.unwrap();
    assert_eq!(end(&w, false, "review", 1, "FAIL").await, NOTHING);

    let answer = command(&w, route("ship")).await;

    assert_eq!(answer["waits_for"], serde_json::json!(["docs"]), "{answer}");
    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::AwaitingUser);
    assert_eq!(run.awaiting_reason.as_deref(), Some("session_died: gone"));
    let lap = retry(&w, "docs").await;
    assert_eq!(end(&w, false, "docs", lap, "x").await, ["ship1"]);
}
