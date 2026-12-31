//! A command that changes the bounds of a loop, in a Run where a person stopped a
//! node: the node stays stopped, the laps given are played, and the Run waits for
//! its user behind that node as soon as nothing else can run.

use std::collections::HashMap;

use axum::http::StatusCode;
use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::run_pipeline::SaveRunPipelineRequest;
use pdo_run::application::stop_node::StopNode;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::end_race::{cancel_run, command, pause_run};
use crate::failed_lap::fail;
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};
use crate::surfaces::body;

/// The loop `build -> review`, and `docs` beside it; both lead to `ship`.
const SHIP: [Edge; 7] = [
    ("start", "build", ""),
    ("start", "docs", ""),
    ("build", "review", ""),
    ("review", "build", "FAIL"),
    ("review", "ship", "PASS"),
    ("docs", "ship", ""),
    ("ship", "end", ""),
];
const NOTHING: [&str; 0] = [];

/// `SHIP`, its loop of `laps` laps.
fn ship(laps: i64) -> String {
    let lp =
        format!("  - {{ id: lp, kind: bounded, members: [build, review], max_iter: {laps} }}\n");
    yaml_of(&SHIP, "build, review, docs, ship", &lp)
}

fn cap(laps: i64) -> serde_json::Value {
    serde_json::json!({ "kind": "set_region_max_iter", "region_id": "lp", "max_iter": laps })
}

fn bump(laps: i64) -> serde_json::Value {
    serde_json::json!({ "kind": "bump_region", "region_id": "lp", "additional_iter": laps })
}

fn cost() -> serde_json::Value {
    serde_json::json!({ "kind": "set_region_max_cost", "region_id": "lp", "max_cost_usd": 5 })
}

fn close() -> serde_json::Value {
    serde_json::json!({ "kind": "end_region", "region_id": "lp" })
}

/// `yaml` saved in « Edit for this run ».
async fn save(w: &World, yaml: String) {
    let edited = SaveRunPipelineRequest {
        yaml,
        prompts: HashMap::new(),
    };
    let actor = Actor::LocalOperator;
    let (status, answer) = body(w.runs.save_run_pipeline(&actor, "r1", edited).await).await;
    assert_eq!(status, 200, "{answer}");
    settle().await;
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

/// `node` retried: the lap it runs.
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

fn is_stopped(w: &World, node: &str) -> bool {
    state(w, "r1").node_status(node) == Some(&NodeStatus::Stopped)
}

fn started(w: &World, node: &str) -> usize {
    starts(w).iter().filter(|s| s.starts_with(node)).count()
}

/// The Run waits for its user behind `node`, still stopped.
fn assert_held_by(w: &World, node: &str, after: &str) {
    let run = state(w, "r1");
    let reason = run.awaiting_reason.clone().unwrap_or_default();
    assert_eq!(run.status, RunStatus::AwaitingUser, "{after}: {reason}");
    let said = format!("blocked behind: {node}");
    assert!(reason.contains(&said), "{after}: {reason}");
    assert!(is_stopped(w, node), "{after}");
}

/// Lap `lap` of the loop, ended on `verdict`: what that started.
async fn lap(w: &World, lap: i64, verdict: &str) -> Vec<String> {
    end(w, false, "build", lap, "x").await;
    end(w, false, "review", lap, verdict).await
}

/// The loop out of its only lap, `docs` stopped.
async fn out_of_laps() -> World {
    let w = launch(&ship(1)).await;
    stop(&w, "docs").await;
    assert_eq!(lap(&w, 1, "FAIL").await, NOTHING);
    let code = state(&w, "r1").awaiting_reason_code;
    assert_eq!(code.as_deref(), Some("region_exhausted"));
    w
}

/// The loop left on a PASS, `docs` stopped: `ship` waits for it.
async fn finished() -> World {
    let w = launch(&ship(2)).await;
    stop(&w, "docs").await;
    assert_eq!(lap(&w, 1, "PASS").await, NOTHING);
    assert_held_by(&w, "docs", "the PASS");
    w
}

#[tokio::test]
async fn the_laps_given_are_played_and_the_node_stopped_beside_them_stays_so() {
    for gesture in ["cap", "bump", "edit"] {
        let w = out_of_laps().await;

        match gesture {
            "cap" => drop(command(&w, cap(2)).await),
            "bump" => drop(command(&w, bump(1)).await),
            _ => save(&w, ship(2)).await,
        }

        assert_eq!(starts(&w).last().unwrap(), "build2", "{gesture}");
        assert!(is_stopped(&w, "docs"), "{gesture}");
        assert_eq!(lap(&w, 2, "PASS").await, NOTHING, "{gesture}");
        assert_held_by(&w, "docs", gesture);
        assert_eq!(started(&w, "docs"), 1, "{gesture}");

        let docs = retry(&w, "docs").await;
        assert_eq!(end(&w, false, "docs", docs, "x").await, ["ship1"]);
        end(&w, false, "ship", 1, "x").await;
        assert_eq!(state(&w, "r1").status, RunStatus::Completed, "{gesture}");
    }
}

/// The loop is over: the command starts nothing, and the Run says at once what it
/// waits for, again and again, as does the answer.
#[tokio::test]
async fn a_finished_loop_leaves_the_run_waiting_for_the_stopped_node() {
    for gesture in [cap(5), bump(1), cost(), close()] {
        let w = finished().await;
        let before = starts(&w);

        for _ in 0..2 {
            let answer = command(&w, gesture.clone()).await;

            assert_eq!(answer["run_status"], "awaiting_user", "{answer}");
            let reason = answer["reason"].as_str().unwrap_or_default();
            assert!(reason.contains("blocked behind: docs"), "{answer}");
            assert_held_by(&w, "docs", &gesture.to_string());
            assert_eq!(starts(&w), before, "{gesture}");
        }

        let by_hand = serde_json::json!({ "kind": "start_node", "node_id": "docs" });
        command(&w, by_hand).await;
        let docs = state(&w, "r1").nodes["docs"].iter;
        assert_eq!(end(&w, false, "docs", docs, "x").await, ["ship1"]);
    }
}

/// All of them, one after the other: `docs` started once only.
#[tokio::test]
async fn the_commands_follow_each_other_and_the_node_stays_stopped() {
    let w = finished().await;
    for gesture in [cap(5), cost(), close(), bump(1), cap(1)] {
        command(&w, gesture.clone()).await;
        assert_held_by(&w, "docs", &gesture.to_string());
    }
    assert_eq!(started(&w, "docs"), 1);
}

/// No lap given: the loop still waits for its user, and so does the stopped node.
#[tokio::test]
async fn a_loop_still_out_of_laps_keeps_its_reason_and_the_node_stopped() {
    for (gesture, code) in [
        (cap(1), "region_exhausted"),
        (cost(), "region_exhausted"),
        (close(), "region_ended_unrouted"),
    ] {
        let w = out_of_laps().await;

        command(&w, gesture.clone()).await;

        let run = state(&w, "r1");
        assert_eq!(run.awaiting_reason_code.as_deref(), Some(code), "{gesture}");
        assert!(is_stopped(&w, "docs"), "{gesture}");
        assert!(run.is_pruned("ship") || run.node_status("ship").is_none());
        assert_eq!(started(&w, "docs"), 1, "{gesture}");
    }
}

/// `build` stopped in lap 2: no command runs it again, and the reason names it.
#[tokio::test]
async fn a_member_stopped_in_the_lap_in_progress_stays_so() {
    for gesture in [cap(1), cap(5), bump(1), cost(), close()] {
        let w = launch(&ship(3)).await;
        assert_eq!(lap(&w, 1, "FAIL").await, ["build2"]);
        stop(&w, "build").await;
        end(&w, false, "docs", 1, "x").await;
        assert_held_by(&w, "build", "the end of docs");
        let before = starts(&w);

        for _ in 0..2 {
            command(&w, gesture.clone()).await;
            assert_held_by(&w, "build", &gesture.to_string());
            assert_eq!(starts(&w), before, "{gesture}");
        }

        let build = retry(&w, "build").await;
        assert_eq!(end(&w, false, "build", build, "x").await, ["review2"]);
        assert_eq!(end(&w, false, "review", 2, "PASS").await, ["ship1"]);
    }
}

/// `docs` failed, not stopped: nothing else can run either, and the Run says so as
/// soon as the command returns, whoever its reason named before.
#[tokio::test]
async fn a_failed_node_holds_the_run_at_once_too() {
    let route = serde_json::json!({ "kind": "force_route", "from": "review", "target": "ship" });
    let reopen = serde_json::json!({ "kind": "reopen_run" });
    for gesture in [cap(5), bump(1), cost(), close(), route, reopen] {
        let w = launch(&ship(2)).await;
        fail(&w, "docs", 1).await;
        assert_eq!(lap(&w, 1, "PASS").await, NOTHING);
        let before = starts(&w);

        for _ in 0..2 {
            let answer = command(&w, gesture.clone()).await;

            assert_eq!(answer["run_status"], "awaiting_user", "{gesture} {answer}");
            let run = state(&w, "r1");
            let reason = run.awaiting_reason.clone().unwrap_or_default();
            assert!(
                reason.contains("blocked behind: docs"),
                "{gesture} {reason}"
            );
            assert_eq!(run.node_status("docs"), Some(&NodeStatus::Failed));
            assert_eq!(starts(&w), before, "{gesture}");
        }

        let docs = retry(&w, "docs").await;
        assert_eq!(end(&w, false, "docs", docs, "x").await, ["ship1"]);
    }
}

/// A pause lifted the wait: the resume puts the Run back behind the failed node.
#[tokio::test]
async fn a_run_resumed_with_a_failed_node_waits_for_it_at_once() {
    let w = launch(&ship(2)).await;
    fail(&w, "docs", 1).await;
    assert_eq!(lap(&w, 1, "PASS").await, NOTHING);
    command(&w, pause_run()).await;

    let resume = serde_json::json!({ "kind": "resume_run" });
    let answer = command(&w, resume).await;

    assert_eq!(answer["run_status"], "awaiting_user", "{answer}");
    let reason = answer["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("blocked behind: docs"), "{answer}");
}

/// The lap given is played though `docs` failed, and its end leaves the Run
/// waiting for it.
#[tokio::test]
async fn the_laps_given_past_a_failed_node_end_on_that_node() {
    let w = launch(&ship(1)).await;
    fail(&w, "docs", 1).await;
    assert_eq!(lap(&w, 1, "FAIL").await, NOTHING);
    command(&w, cap(2)).await;
    assert_eq!(starts(&w).last().unwrap(), "build2");
    assert_eq!(state(&w, "r1").status, RunStatus::Running);

    assert_eq!(lap(&w, 2, "PASS").await, NOTHING);

    let run = state(&w, "r1");
    let reason = run.awaiting_reason.clone().unwrap_or_default();
    assert_eq!(run.status, RunStatus::AwaitingUser, "{reason}");
    assert!(reason.contains("blocked behind: docs"), "{reason}");
}

/// The node that failed is in the lap in progress of another loop: that loop, still
/// open, does not delay the wait.
#[tokio::test]
async fn a_node_that_failed_in_another_loop_holds_the_run_at_once() {
    let mut edges = SHIP[..5].to_vec();
    edges.extend([
        ("docs", "check", ""),
        ("check", "docs", "FAIL"),
        ("check", "ship", "PASS"),
        ("ship", "end", ""),
    ]);
    let loops = "  - { id: lp, kind: bounded, members: [build, review], max_iter: 2 }\n  \
                 - { id: other, kind: bounded, members: [docs, check], max_iter: 2 }\n";
    for gesture in [cap(5), bump(1), cost(), close()] {
        let w = launch(&yaml_of(&edges, "build, review, docs, check, ship", loops)).await;
        end(&w, false, "docs", 1, "x").await;
        assert_eq!(end(&w, false, "check", 1, "FAIL").await, ["docs2"]);
        fail(&w, "docs", 2).await;
        assert_eq!(lap(&w, 1, "PASS").await, NOTHING);

        command(&w, gesture.clone()).await;

        let run = state(&w, "r1");
        let reason = run.awaiting_reason.clone().unwrap_or_default();
        assert_eq!(run.status, RunStatus::AwaitingUser, "{gesture}");
        assert!(
            reason.contains("blocked behind: docs"),
            "{gesture} {reason}"
        );
    }
}

/// `docs` asks its user something: the answer quotes the question, no incident,
/// whether `review` is at work or not.
#[tokio::test]
async fn a_run_whose_node_asks_a_question_is_not_said_interrupted() {
    let resume = serde_json::json!({ "kind": "resume_run" });
    for gesture in [cap(5), cost(), close(), resume] {
        for at_work in [true, false] {
            let w = launch(&ship(2)).await;
            let mut asks = event("r1", EventKind::NodeAwaitingUser, Some("docs"));
            asks.payload = Some(serde_json::json!({ "message": "Which docs?" }));
            w.runs.append_event().execute(&asks).await.unwrap();
            end(&w, false, "build", 1, "x").await;
            if !at_work {
                end(&w, false, "review", 1, "PASS").await;
            }

            let answer = command(&w, gesture.clone()).await;

            assert_eq!(answer["run_status"], "awaiting_user", "{gesture} {answer}");
            let said = "a node waits for its user: Which docs?";
            assert_eq!(answer["reason"], said, "{gesture} {at_work}");
            assert_eq!(answer["noop"], true, "{gesture} {at_work}");
        }
    }
}

/// `lint`, stopped beside `review` in the last lap: no command runs that lap of it
/// again, and a Run still out of laps names it.
#[tokio::test]
async fn a_member_stopped_beside_the_one_that_decides_does_not_hold_the_laps() {
    let edges = [
        ("start", "build", ""),
        ("build", "review", ""),
        ("build", "lint", ""),
        ("review", "build", "FAIL"),
        ("review", "end", "PASS"),
    ];
    let lp = "  - { id: lp, kind: bounded, members: [build, review, lint], max_iter: 1 }\n";
    for gesture in [cap(2), bump(1), cost(), cap(1), close()] {
        let w = launch(&yaml_of(&edges, "build, review, lint", lp)).await;
        end(&w, false, "build", 1, "x").await;
        stop(&w, "lint").await;
        assert_eq!(end(&w, false, "review", 1, "FAIL").await, NOTHING);

        command(&w, gesture.clone()).await;

        match gesture == cap(2) || gesture == bump(1) {
            true => {
                assert_eq!(starts(&w).last().unwrap(), "build2", "{gesture}");
                assert_eq!(end(&w, false, "build", 2, "x").await, ["review2"]);
            }
            false => assert_held_by(&w, "lint", &gesture.to_string()),
        }
        assert!(is_stopped(&w, "lint"), "{gesture}");
        assert_eq!(started(&w, "lint"), 1, "{gesture}");
    }
}

/// A cancel stops whatever is at work: the command that takes the Run up again
/// starts it again at once, as a reopen does.
#[tokio::test]
async fn a_cancelled_run_starts_again_what_the_cancel_stopped() {
    let reopen = serde_json::json!({ "kind": "reopen_run" });
    for gesture in [cap(5), bump(1), cost(), reopen] {
        let w = launch(&ship(2)).await;
        assert_eq!(lap(&w, 1, "PASS").await, NOTHING);
        command(&w, cancel_run()).await;
        assert!(is_stopped(&w, "docs"));

        command(&w, gesture.clone()).await;

        assert_eq!(state(&w, "r1").status, RunStatus::Running, "{gesture}");
        assert_eq!(started(&w, "docs"), 2, "{gesture}");
        assert_eq!(end(&w, false, "docs", 1, "x").await, ["ship1"], "{gesture}");
    }
}
