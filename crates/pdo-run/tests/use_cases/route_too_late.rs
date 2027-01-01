//! A route forced to a node whose next node already ran is refused, and the answer
//! names that node: nothing is written, nothing runs, the Run stays as it is. A
//! next node that ran an earlier lap alone, or that was skipped, refuses nothing.

use pdo_kernel::Actor;
use pdo_run::application::stop_node::StopNode;
use pdo_run::domain::state::{NodeStatus, RunState, RunStatus};

use crate::end_race::{cancel_run, command, send};
use crate::fakes::*;
use crate::loop_laps::{end, launch, yaml_of, Edge};

/// The loop `build ⇄ review` leaves for `publish → ship` on a PASS; `docs`, beside
/// it, leads to `ship` too.
const SHIP: [Edge; 8] = [
    ("start", "build", ""),
    ("start", "docs", ""),
    ("build", "review", ""),
    ("review", "build", "FAIL"),
    ("review", "publish", "PASS"),
    ("publish", "ship", ""),
    ("docs", "ship", ""),
    ("ship", "end", ""),
];
const NODES: &str = "build, review, docs, publish, ship";
const ONE_LAP: &str = "  - { id: lp, kind: bounded, members: [build, review], max_iter: 1 }\n";

/// The loop `build → publish → ship → check ⇄`; `build` goes round `publish` on a NO.
const LAPS: [Edge; 7] = [
    ("start", "build", ""),
    ("build", "publish", "GO"),
    ("build", "ship", "NO"),
    ("publish", "ship", ""),
    ("ship", "check", ""),
    ("check", "build", "FAIL"),
    ("check", "end", "PASS"),
];
const THREE_LAPS: &str =
    "  - { id: lp, kind: bounded, members: [build, publish, ship, check], max_iter: 3 }\n";

const NOTHING: [&str; 0] = [];

fn force(from: &str, target: &str) -> serde_json::Value {
    serde_json::json!({ "kind": "force_route", "from": from, "target": target })
}

fn run(w: &World) -> RunState {
    state(w, "r1")
}

/// `SHIP`, its loop out of laps: `publish` is skipped and `ship` starts.
async fn shipping() -> World {
    let w = launch(&yaml_of(&SHIP, NODES, ONE_LAP)).await;
    end(&w, false, "docs", 1, "x").await;
    end(&w, false, "build", 1, "x").await;
    assert_eq!(end(&w, false, "review", 1, "FAIL").await, ["ship1"]);
    w
}

/// The route is refused because `ran` ran, and the Run is as it was.
async fn assert_refused(w: &World, from: &str, target: &str, ran: &str) {
    let (log, status) = (kinds(w, "r1"), run(w).status);

    let (code, answer) = send(w, force(from, target)).await.await.unwrap();
    settle().await;

    assert_eq!(code, 409, "{answer}");
    assert_eq!(answer["error"], "next_node_already_ran", "{answer}");
    assert_eq!(answer["already_ran"], serde_json::json!([ran]), "{answer}");
    let why = answer["message"].as_str().unwrap();
    let said = format!("The route to '{target}' is refused: '{ran}' already ran");
    let way_on = format!("To run '{target}', use its ▶ (pdo node start r1 {target}).");
    assert!(why.starts_with(&said) && why.ends_with(&way_on), "{why}");
    assert_eq!(kinds(w, "r1"), log);
    assert_eq!(run(w).status, status);
}

/// `ship` at work, or over: the Run then waits for its user, out of laps.
#[tokio::test]
async fn a_route_to_a_node_whose_next_node_ran_is_refused() {
    let w = shipping().await;
    assert_refused(&w, "lp", "publish", "ship").await;

    end(&w, false, "ship", 1, "x").await;

    assert_eq!(run(&w).status, RunStatus::AwaitingUser);
    let reason = run(&w).awaiting_reason;
    for from in ["lp", "review"] {
        assert_refused(&w, from, "publish", "ship").await;
    }
    assert_eq!(run(&w).awaiting_reason, reason);
    assert!(run(&w).is_pruned("publish"));
}

/// A Run that is over stays over: completed, or cancelled.
#[tokio::test]
async fn a_refused_route_does_not_open_the_run_again() {
    let straight: Vec<Edge> = SHIP.iter().filter(|e| e.1 != "build").copied().collect();
    let edges = [&straight[..], &[("start", "build", "")]].concat();
    let w = launch(&yaml_of(&edges, NODES, "")).await;
    end(&w, false, "build", 1, "x").await;
    end(&w, false, "review", 1, "FAIL").await;
    end(&w, false, "docs", 1, "x").await;
    end(&w, false, "ship", 1, "x").await;
    assert_eq!(run(&w).status, RunStatus::Completed);
    assert_refused(&w, "review", "publish", "ship").await;

    let w = shipping().await;
    end(&w, false, "ship", 1, "x").await;
    command(&w, cancel_run()).await;
    assert_eq!(run(&w).status, RunStatus::Halted);
    assert_refused(&w, "lp", "publish", "ship").await;
}

#[tokio::test]
async fn the_node_the_route_was_refused_to_starts_by_hand() {
    let w = shipping().await;
    end(&w, false, "ship", 1, "x").await;
    assert_refused(&w, "lp", "publish", "ship").await;

    let start = serde_json::json!({ "kind": "start_node", "node_id": "publish" });
    command(&w, start).await;

    let publish = &run(&w).nodes["publish"];
    assert_eq!(publish.status, NodeStatus::Running);
}

/// `ship` leads to `End` alone, which is no work: nothing after it ran.
#[tokio::test]
async fn a_route_to_a_node_that_leads_to_end_alone_is_taken() {
    let edges: Vec<Edge> = SHIP.iter().filter(|e| e.0 != "docs").copied().collect();
    let w = launch(&yaml_of(&edges, NODES, ONE_LAP)).await;
    end(&w, false, "docs", 1, "x").await;
    end(&w, false, "build", 1, "x").await;
    end(&w, false, "review", 1, "FAIL").await;
    assert!(run(&w).is_pruned("publish") && run(&w).is_pruned("ship"));

    let answer = command(&w, force("lp", "ship")).await;

    assert_eq!(answer["spawned"][0]["node_id"], "ship", "{answer}");
    end(&w, false, "ship", 1, "x").await;
    assert_eq!(run(&w).status, RunStatus::Completed);
}

/// `ship`, stopped, will be played again: it may read `publish` then.
#[tokio::test]
async fn a_next_node_its_user_stopped_does_not_refuse_the_route() {
    let w = shipping().await;
    let stop = StopNode {
        run_id: "r1".into(),
        node_id: "ship".into(),
    };
    w.runs.stop_node(&Actor::LocalOperator, stop).await;
    settle().await;

    let answer = command(&w, force("lp", "publish")).await;

    assert_eq!(answer["spawned"][0]["node_id"], "publish", "{answer}");
}

/// Lap 1 of `LAPS` over, by `publish` or round it, `build` at work at lap 2.
async fn at_lap_2(first: &str) -> World {
    let w = launch(&yaml_of(&LAPS, "build, publish, ship, check", THREE_LAPS)).await;
    end(&w, false, "build", 1, first).await;
    if first == "GO" {
        end(&w, false, "publish", 1, "x").await;
    }
    end(&w, false, "ship", 1, "x").await;
    assert_eq!(end(&w, false, "check", 1, "FAIL").await, ["build2"]);
    w
}

/// `publish` ran lap 1, or was skipped: either way it runs lap 2, then `ship`.
#[tokio::test]
async fn a_next_node_that_ran_an_earlier_lap_lets_the_route_be_taken() {
    for first in ["GO", "NO"] {
        for sweep_first in [false, true] {
            let w = at_lap_2(first).await;

            let answer = command(&w, force("build", "publish")).await;

            assert_eq!(answer["waits_for"], serde_json::json!(["build"]), "{first}");
            let started = end(&w, sweep_first, "build", 2, "NO").await;
            assert_eq!(started, ["publish2"], "{first}");
            // At this lap, nothing ran without it yet.
            assert_eq!(end(&w, sweep_first, "publish", 2, "x").await, ["ship2"]);
            assert_eq!(end(&w, sweep_first, "ship", 2, "x").await, ["check2"]);
            end(&w, sweep_first, "check", 2, "PASS").await;
            assert_eq!(run(&w).status, RunStatus::Completed, "{first}");
        }
    }
}

/// `build` ended lap 2 on a verdict that leads nowhere.
#[tokio::test]
async fn a_route_forced_once_its_source_ended_the_lap_starts_the_target_at_that_lap() {
    for first in ["GO", "NO"] {
        let w = at_lap_2(first).await;
        assert_eq!(end(&w, false, "build", 2, "ASK").await, NOTHING);
        assert_eq!(run(&w).status, RunStatus::AwaitingUser);

        let answer = command(&w, force("build", "publish")).await;

        let spawned = serde_json::json!([{ "node_id": "publish", "iter": 2 }]);
        assert_eq!(answer["spawned"], spawned, "{first}: {answer}");
        assert_eq!(end(&w, false, "publish", 2, "x").await, ["ship2"]);
    }
}

/// The route forced at lap 2 holds at lap 3: `publish` waits for `build` there too.
#[tokio::test]
async fn a_route_forced_inside_a_loop_starts_its_target_once_a_lap() {
    let w = at_lap_2("GO").await;
    command(&w, force("build", "publish")).await;
    end(&w, false, "build", 2, "NO").await;
    end(&w, false, "publish", 2, "x").await;
    end(&w, false, "ship", 2, "x").await;

    assert_eq!(end(&w, false, "check", 2, "FAIL").await, ["build3"]);
    assert_eq!(end(&w, false, "build", 3, "NO").await, ["publish3"]);
    assert_eq!(end(&w, false, "publish", 3, "x").await, ["ship3"]);
}

/// In the lap in progress, the rule holds inside a loop too.
#[tokio::test]
async fn a_next_node_that_ran_this_lap_refuses_the_route_inside_a_loop() {
    let w = at_lap_2("GO").await;
    assert_eq!(end(&w, false, "build", 2, "NO").await, ["ship2"]);
    assert_refused(&w, "build", "publish", "ship").await;
}
