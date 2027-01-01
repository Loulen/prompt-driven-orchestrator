//! What a command on the routing answers: the state of the Run after it, `noop`
//! only when nothing changed, and for a loop closed by hand that it is closed and
//! where to go on from, never its cap (ADR-0025).

use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::RunStatus;
use serde_json::{json, Value};

use crate::end_race::{command, pause_run};
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};

/// `build` and `review` work in the loop `l`, left for `End` on a PASS.
const LOOP: [Edge; 4] = [
    ("start", "build", ""),
    ("build", "review", ""),
    ("review", "build", "FAIL"),
    ("review", "end", "PASS"),
];
const CAPPED: &str = "  - { id: l, kind: bounded, members: [build, review], max_iter: 3 }\n";

async fn in_the_loop() -> World {
    let yaml = yaml_of(&LOOP, "build, review", CAPPED).replace("name: review", "name: Review it");
    launch(&yaml).await
}

fn on_the_loop(kind: &str) -> Value {
    json!({ "kind": kind, "region_id": "l" })
}

fn bump() -> Value {
    json!({ "kind": "bump_region", "region_id": "l", "additional_iter": 1 })
}

fn cap(laps: i64) -> Value {
    json!({ "kind": "set_region_max_iter", "region_id": "l", "max_iter": laps })
}

fn max_cost(usd: f64) -> Value {
    json!({ "kind": "set_region_max_cost", "region_id": "l", "max_cost_usd": usd })
}

fn force(from: &str) -> Value {
    json!({ "kind": "force_route", "from": from, "target": "end" })
}

/// Lap `lap` runs and is refused.
async fn refuse(w: &World, lap: i64) {
    end(w, false, "build", lap, "x").await;
    end(w, false, "review", lap, "FAIL").await;
}

/// The loop closed during lap 1, which `review` then refuses.
async fn closed() -> World {
    let w = in_the_loop().await;
    command(&w, on_the_loop("end_region")).await;
    refuse(&w, 1).await;
    w
}

fn reason(answer: &Value) -> &str {
    answer["reason"].as_str().unwrap_or_default()
}

fn assert_says_closed(said: &str) {
    assert!(said.contains("loop 'l' is closed"), "{said}");
    assert!(
        said.contains("Force the route from 'Review it' (id review)"),
        "{said}"
    );
    for cap in ["max_iter", "cap", "Raise"] {
        assert!(!said.contains(cap), "{cap}: {said}");
    }
}

#[tokio::test]
async fn a_run_that_waits_on_a_closed_loop_names_the_node_to_go_on_from() {
    let w = closed().await;

    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::AwaitingUser);
    assert_eq!(
        run.awaiting_reason_code.as_deref(),
        Some("region_ended_unrouted")
    );
    assert_says_closed(&run.awaiting_reason.unwrap());
}

#[tokio::test]
async fn laps_given_to_a_closed_loop_leave_the_run_as_it_is() {
    for sent in [bump(), cap(9), max_cost(50.0)] {
        let w = closed().await;
        let before = state(&w, "r1").awaiting_reason;
        let log = kinds(&w, "r1").len();

        let answer = command(&w, sent.clone()).await;

        assert_eq!(answer["noop"], true, "{answer}");
        assert_eq!(answer["run_status"], "awaiting_user", "{answer}");
        assert_says_closed(reason(&answer));
        assert_eq!(state(&w, "r1").awaiting_reason, before);
        // The command alone: the Run was neither set going nor parked again.
        assert_eq!(kinds(&w, "r1")[log..], [EventKind::CommandIssued], "{sent}");
    }
}

/// Closed while its lap runs: nothing asks for another one yet.
#[tokio::test]
async fn laps_given_to_a_loop_closed_during_its_lap_say_it_is_closed() {
    let w = in_the_loop().await;
    command(&w, on_the_loop("end_region")).await;

    let answer = command(&w, bump()).await;

    assert_eq!(answer["noop"], true, "{answer}");
    assert_eq!(answer["run_status"], "running", "{answer}");
    assert_eq!(
        reason(&answer),
        "loop 'l' is closed (end_region) and starts no more laps."
    );
}

/// A closed loop does not bring back a Run that ended.
#[tokio::test]
async fn laps_given_to_the_closed_loop_of_a_cancelled_run_do_not_reopen_it() {
    let w = closed().await;
    command(&w, json!({ "kind": "cancel_run" })).await;

    let answer = command(&w, bump()).await;

    assert_eq!(answer["run_status"], "halted", "{answer}");
    assert_eq!(answer["noop"], true, "{answer}");
    assert_eq!(state(&w, "r1").status, RunStatus::Halted);
}

#[tokio::test]
async fn a_route_that_completes_the_run_says_so_and_the_same_again_is_a_noop() {
    for from in ["review", "l"] {
        let w = closed().await;

        assert_eq!(
            command(&w, force(from)).await,
            json!({ "ok": true, "run_status": "completed", "reason": "run completed" })
        );
        assert_eq!(state(&w, "r1").status, RunStatus::Completed);

        assert_eq!(
            command(&w, force(from)).await,
            json!({
                "ok": true, "run_status": "completed", "noop": true,
                "reason": "the run is already completed"
            })
        );
    }
}

/// Paused, the Run goes on: no node starts, and its state changed.
#[tokio::test]
async fn a_resume_that_starts_nothing_says_the_run_goes_on() {
    let w = in_the_loop().await;
    command(&w, pause_run()).await;

    let answer = command(&w, json!({ "kind": "resume_run" })).await;
    assert_eq!(answer["run_status"], "running", "{answer}");
    assert_eq!(answer.get("noop"), None, "{answer}");

    let again = command(&w, json!({ "kind": "resume_run" })).await;
    assert_eq!(again["run_status"], "running", "{again}");
    assert_eq!(again["noop"], true, "{again}");
    assert!(!reason(&again).is_empty(), "{again}");
}

/// Closed while it waited out of laps, the Run waits for something else.
#[tokio::test]
async fn a_loop_closed_once_out_of_laps_changes_what_the_run_waits_for() {
    let w = in_the_loop().await;
    for lap in 1..=3 {
        refuse(&w, lap).await;
    }
    let same_cap = command(&w, cap(3)).await;
    assert_eq!(same_cap["noop"], true, "{same_cap}");
    assert_eq!(same_cap["run_status"], "awaiting_user", "{same_cap}");

    let answer = command(&w, on_the_loop("end_region")).await;

    assert_eq!(answer.get("noop"), None, "{answer}");
    assert_eq!(answer["run_status"], "awaiting_user", "{answer}");
    assert_says_closed(reason(&answer));
}

/// Each command of the contract that starts a node: `spawned`, no `noop`.
#[tokio::test]
async fn a_command_that_starts_a_node_names_it_and_the_state_of_the_run() {
    for sent in [bump(), cap(4)] {
        let w = in_the_loop().await;
        for lap in 1..=3 {
            refuse(&w, lap).await;
        }

        assert_eq!(
            command(&w, sent).await,
            json!({
                "ok": true, "run_status": "running",
                "spawned": [{ "node_id": "build", "iter": 4 }]
            })
        );
        assert_eq!(starts(&w).last().unwrap(), "build4");
    }
}

/// `build` was stopped by the cancel: the reopen starts it again.
#[tokio::test]
async fn a_reopen_carries_the_state_of_the_run() {
    let w = in_the_loop().await;
    command(&w, json!({ "kind": "cancel_run" })).await;

    let answer = command(&w, json!({ "kind": "reopen_run" })).await;

    assert_eq!(answer["run_status"], "running", "{answer}");
    assert_eq!(answer["spawned"][0]["node_id"], "build", "{answer}");
}

/// The target waits: the route is taken, and the answer names what holds it.
#[tokio::test]
async fn a_route_whose_target_waits_is_no_noop() {
    let edges = [
        ("start", "review", ""),
        ("start", "docs", ""),
        ("review", "ship", "PASS"),
        ("docs", "ship", ""),
        ("ship", "end", ""),
    ];
    let w = launch(&yaml_of(&edges, "review, docs, ship", "")).await;
    end(&w, false, "review", 1, "FAIL").await;
    let route = json!({ "kind": "force_route", "from": "review", "target": "ship" });

    assert_eq!(
        command(&w, route).await,
        json!({
            "ok": true, "run_status": "running", "waits_for": ["docs"],
            "reason": "'ship' waits for 'docs'"
        })
    );
}
