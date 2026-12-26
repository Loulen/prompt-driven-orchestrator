//! A lap that opened without its first node: a Pause falls between the two, or
//! in the middle of that node's launch. The Resume starts it, once.

use std::sync::Arc;

use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::RunStatus;

use crate::end_race::{command, pause_run};
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};

/// `b` runs between `a` and the join `c`, which `a` feeds too.
const TRIANGLE: [Edge; 6] = [
    ("start", "a", ""),
    ("a", "b", ""),
    ("b", "c", ""),
    ("a", "c", ""),
    ("c", "a", "FAIL"),
    ("c", "end", "PASS"),
];
const THREE_LAPS: &str = "  - { id: l, kind: bounded, members: [a, b, c], max_iter: 3 }\n";

fn resume() -> serde_json::Value {
    serde_json::json!({ "kind": "resume_run" })
}

/// The laps the log opens, one entry for each time. Lap 1 has none.
fn laps_opened(w: &World) -> Vec<i64> {
    let events = w.store.events.lock().unwrap();
    events
        .iter()
        .filter(|e| e.kind == EventKind::LoopIterStarted)
        .map(|e| e.payload.as_ref().unwrap()["iter"].as_i64().unwrap())
        .collect()
}

/// `node` ends lap 1 with FAIL, and the Run is paused right after lap 2 opens.
async fn paused_as_lap_2_opens(w: &World, node: &str) {
    let opened = Arc::new(Pause {
        kind: EventKind::LoopIterStarted,
        reached: Default::default(),
        go: Default::default(),
    });
    *w.store.pause.lock().unwrap() = Some(opened.clone());
    let (started, ()) = tokio::join!(end(w, false, node, 1, "FAIL"), async {
        opened.reached.notified().await;
        command(w, pause_run()).await;
        opened.go.notify_one();
    });
    assert_eq!(started, Vec::<String>::new());
    assert_eq!(state(w, "r1").loop_states["l"].current_iter, 2);
    assert_eq!(state(w, "r1").status, RunStatus::Paused);
}

/// The triangle, `c` about to end lap 1.
async fn c_at_work() -> World {
    let w = launch(&yaml_of(&TRIANGLE, "a, b, c", THREE_LAPS)).await;
    end(&w, false, "a", 1, "x").await;
    end(&w, false, "b", 1, "x").await;
    w
}

/// Lap 2 from its first node to the end of the Run.
async fn lap_2_ends_the_run(w: &World) {
    assert_eq!(end(w, false, "a", 2, "x").await, ["b2"]);
    assert_eq!(end(w, false, "b", 2, "x").await, ["c2"]);
    end(w, false, "c", 2, "PASS").await;
    assert_eq!(state(w, "r1").status, RunStatus::Completed);
}

#[tokio::test]
async fn a_run_paused_as_a_lap_opens_starts_its_first_node_once_on_resume() {
    let w = c_at_work().await;
    paused_as_lap_2_opens(&w, "c").await;

    let answer = command(&w, resume()).await;

    assert_eq!(answer["spawned"][0]["node_id"], "a", "{answer}");
    assert_eq!(starts(&w), ["a1", "b1", "c1", "a2"]);
    command(&w, pause_run()).await;
    command(&w, resume()).await;
    assert_eq!(starts(&w).len(), 4, "a second Resume starts nothing");
    assert_eq!(laps_opened(&w), [2]);
    lap_2_ends_the_run(&w).await;
}

/// `c` and `d` both ask for lap 2: one of them opened it, the other one ended
/// during the pause.
#[tokio::test]
async fn two_members_that_ask_for_the_open_lap_start_it_once() {
    let edges = [
        ("start", "a", ""),
        ("a", "c", ""),
        ("a", "d", ""),
        ("c", "a", "FAIL"),
        ("d", "a", "FAIL"),
        ("c", "end", "PASS"),
    ];
    let loops = "  - { id: l, kind: bounded, members: [a, c, d], max_iter: 3 }\n";
    let w = launch(&yaml_of(&edges, "a, c, d", loops)).await;
    end(&w, false, "a", 1, "x").await;
    paused_as_lap_2_opens(&w, "c").await;
    end(&w, false, "d", 1, "FAIL").await;

    command(&w, resume()).await;

    assert_eq!(starts(&w), ["a1", "c1", "d1", "a2"]);
    assert_eq!(laps_opened(&w), [2]);
    assert_eq!(end(&w, false, "a", 2, "x").await, ["c2", "d2"]);
}

/// Another member of lap 1 is still at work when the lap it ends is over: its
/// back-edge asks for a lap already started.
#[tokio::test]
async fn a_member_late_by_a_lap_does_not_start_the_lap_again() {
    let edges = [
        ("start", "a", ""),
        ("a", "c", ""),
        ("a", "d", ""),
        ("c", "a", "FAIL"),
        ("d", "a", "FAIL"),
        ("c", "end", "PASS"),
    ];
    let loops = "  - { id: l, kind: bounded, members: [a, c, d], max_iter: 3 }\n";
    let w = launch(&yaml_of(&edges, "a, c, d", loops)).await;
    end(&w, false, "a", 1, "x").await;
    assert_eq!(end(&w, false, "c", 1, "FAIL").await, ["a2"]);
    assert_eq!(end(&w, false, "a", 2, "x").await, ["c2"]);

    assert_eq!(end(&w, false, "d", 1, "FAIL").await, ["d2"]);

    assert_eq!(laps_opened(&w), [2]);
}

/// A Retry of `a` plays lap 1 again, though lap 2 is open: it then goes on.
#[tokio::test]
async fn the_first_node_retried_at_the_lap_before_the_open_one_leads_to_it() {
    let w = c_at_work().await;
    paused_as_lap_2_opens(&w, "c").await;
    // A Run already stuck: its Resume started nothing.
    let resumed = event("r1", EventKind::RunResumed, None);
    w.runs.append_event().execute(&resumed).await.unwrap();

    let retry = RetryNode {
        run_id: "r1".into(),
        node_id: "a".into(),
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
    assert_eq!(answer.status(), 200);
    settle().await;

    assert_eq!(starts(&w)[3..], ["a1"]);
    assert_eq!(end(&w, false, "a", 1, "x").await, ["b1"]);
    assert_eq!(end(&w, false, "b", 1, "x").await, ["c1"]);
    assert_eq!(end(&w, false, "c", 1, "FAIL").await, ["a2"]);
    lap_2_ends_the_run(&w).await;
}

/// The cap lowered under the open lap: it does not start.
#[tokio::test]
async fn an_open_lap_past_the_cap_set_meanwhile_does_not_start() {
    let w = c_at_work().await;
    paused_as_lap_2_opens(&w, "c").await;
    let cap = serde_json::json!({ "kind": "set_region_max_iter", "region_id": "l", "max_iter": 1 });
    command(&w, cap).await;
    let code = state(&w, "r1").awaiting_reason_code;
    assert_eq!(code.as_deref(), Some("region_exhausted"));

    command(&w, resume()).await;

    assert!(state(&w, "r1").is_parked_by_routing());
    assert_eq!(starts(&w), ["a1", "b1", "c1"]);
}

/// The Pause falls after the checks of the launch of `node`, before its
/// `NodeStarted`.
fn pause_during_the_next_launch(w: &World) {
    let store = w.store.clone();
    *w.skills.on_delivery.lock().unwrap() = Some(Box::new(move || {
        let paused = event("r1", EventKind::RunPaused, None);
        store.events.lock().unwrap().push(paused);
    }));
}

#[tokio::test]
async fn a_run_paused_during_a_launch_stays_paused_and_resume_launches_the_node() {
    let w = c_at_work().await;
    pause_during_the_next_launch(&w);
    assert!(end(&w, false, "c", 1, "FAIL").await.is_empty());
    assert_eq!(state(&w, "r1").status, RunStatus::Paused);
    assert!(!kinds(&w, "r1").contains(&EventKind::NodeInterrupted));

    command(&w, resume()).await;

    assert_eq!(starts(&w), ["a1", "b1", "c1", "a2"]);
    lap_2_ends_the_run(&w).await;
}

/// Outside a loop too.
#[tokio::test]
async fn a_node_whose_launch_met_the_pause_starts_on_resume() {
    let edges = [("start", "a", ""), ("a", "b", ""), ("b", "end", "")];
    let w = launch(&yaml_of(&edges, "a, b", "")).await;
    pause_during_the_next_launch(&w);
    assert!(end(&w, false, "a", 1, "x").await.is_empty());
    assert_eq!(state(&w, "r1").status, RunStatus::Paused);

    command(&w, resume()).await;

    assert_eq!(starts(&w), ["a1", "b1"]);
    end(&w, false, "b", 1, "x").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}
