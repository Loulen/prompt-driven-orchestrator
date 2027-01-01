//! The cost cap of a loop that two members send to its next lap at once: it
//! holds the lap that is not open yet, never the one that is.

use std::sync::Arc;

use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::RunStatus;

use crate::end_race::{command, pause_run};
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};

/// `c` and `d` both send the loop back to `a`.
const TWO_WAYS_BACK: [Edge; 6] = [
    ("start", "a", ""),
    ("a", "c", ""),
    ("a", "d", ""),
    ("c", "a", "FAIL"),
    ("d", "a", "FAIL"),
    ("c", "end", "PASS"),
];

fn cost_cap(usd: i64) -> serde_json::Value {
    serde_json::json!({ "kind": "set_region_max_cost", "region_id": "l", "max_cost_usd": usd })
}

/// Lap 1 with `c` and `d` at work. A node costs $1 and the cap is $3: the first
/// of them to end is under it, the second one reaches it.
async fn c_and_d_at_work() -> World {
    let loops = "  - { id: l, kind: bounded, members: [a, c, d], max_iter: 5, max_cost_usd: 3 }\n";
    let w = launch(&yaml_of(&TWO_WAYS_BACK, "a, c, d", loops)).await;
    *w.disk.price.lock().unwrap() = Some(1.0);
    assert_eq!(end(&w, false, "a", 1, "x").await, ["c1", "d1"]);
    w
}

fn parked_on_the_budget(w: &World) -> bool {
    state(w, "r1").awaiting_reason_code.as_deref() == Some("region_budget_exhausted")
}

/// The next reading of the costs waits.
fn slow_cost(w: &World) -> Arc<SlowCost> {
    let slow = Arc::new(SlowCost::default());
    w.disk.slow_costs.lock().unwrap().push_back(slow.clone());
    slow
}

/// Lap 2 passes, and so ends the Run.
async fn lap_2_ends_the_run(w: &World) {
    assert_eq!(end(w, false, "a", 2, "x").await, ["c2", "d2"]);
    end(w, false, "d", 2, "PASS").await;
    end(w, false, "c", 2, "PASS").await;
    assert_eq!(state(w, "r1").status, RunStatus::Completed);
}

/// Stops the writer right after lap 2 opens, `a` still to launch.
fn stop_as_lap_2_opens(w: &World) -> Arc<Pause> {
    let opened = Arc::new(Pause {
        kind: EventKind::LoopIterStarted,
        reached: Default::default(),
        go: Default::default(),
    });
    *w.store.pause.lock().unwrap() = Some(opened.clone());
    opened
}

#[tokio::test]
async fn a_member_that_reaches_the_cap_as_the_lap_opens_does_not_park_the_run() {
    let w = c_and_d_at_work().await;
    let opened = stop_as_lap_2_opens(&w);

    tokio::join!(end(&w, false, "c", 1, "FAIL"), async {
        opened.reached.notified().await;
        tokio::join!(end(&w, false, "d", 1, "FAIL"), async {
            settle().await;
            opened.go.notify_one();
        });
    });

    assert_eq!(state(&w, "r1").status, RunStatus::Running);
    assert_eq!(starts(&w), ["a1", "c1", "d1", "a2"]);
    lap_2_ends_the_run(&w).await;
}

/// The cap still holds the lap after it.
#[tokio::test]
async fn the_lap_after_the_open_one_is_held_by_the_cap() {
    let w = c_and_d_at_work().await;
    let opened = stop_as_lap_2_opens(&w);
    tokio::join!(end(&w, false, "c", 1, "FAIL"), async {
        opened.reached.notified().await;
        tokio::join!(end(&w, false, "d", 1, "FAIL"), async {
            settle().await;
            opened.go.notify_one();
        });
    });
    end(&w, false, "a", 2, "x").await;

    assert!(end(&w, false, "c", 2, "FAIL").await.is_empty());

    assert!(parked_on_the_budget(&w));
}

/// `d` read the Run before the lap opened, and decides after.
#[tokio::test]
async fn a_member_that_read_the_run_before_the_lap_opened_does_not_park_it() {
    let w = c_and_d_at_work().await;
    let (cost_of_c, cost_of_d) = (slow_cost(&w), slow_cost(&w));

    tokio::join!(
        async {
            end(&w, false, "c", 1, "FAIL").await;
            cost_of_d.go.notify_one();
        },
        async {
            cost_of_c.reached.notified().await;
            tokio::join!(end(&w, false, "d", 1, "FAIL"), async {
                cost_of_d.reached.notified().await;
                cost_of_c.go.notify_one();
            });
        }
    );

    assert_eq!(state(&w, "r1").status, RunStatus::Running);
    assert_eq!(starts(&w), ["a1", "c1", "d1", "a2"]);
    lap_2_ends_the_run(&w).await;
}

/// The reverse: `c`, still under the cap, decides once `d` parked the Run.
#[tokio::test]
async fn no_lap_opens_in_a_run_the_cap_of_the_loop_has_just_parked() {
    let w = c_and_d_at_work().await;
    let cost_of_c = slow_cost(&w);

    tokio::join!(end(&w, false, "c", 1, "FAIL"), async {
        cost_of_c.reached.notified().await;
        end(&w, false, "d", 1, "FAIL").await;
        cost_of_c.go.notify_one();
    });

    assert!(parked_on_the_budget(&w));
    assert_eq!(starts(&w), ["a1", "c1", "d1"]);
    command(&w, cost_cap(9)).await;
    assert_eq!(starts(&w), ["a1", "c1", "d1", "a2"]);
    lap_2_ends_the_run(&w).await;
}

/// The Run is paused as lap 2 opens, and `d` reaches the cap meanwhile: the lap
/// was open before that, as if there had been no pause.
#[tokio::test]
async fn a_lap_opened_under_the_cap_starts_on_resume() {
    let w = c_and_d_at_work().await;
    let opened = stop_as_lap_2_opens(&w);
    tokio::join!(end(&w, false, "c", 1, "FAIL"), async {
        opened.reached.notified().await;
        command(&w, pause_run()).await;
        opened.go.notify_one();
    });
    end(&w, false, "d", 1, "FAIL").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Paused);

    command(&w, serde_json::json!({ "kind": "resume_run" })).await;

    assert_eq!(starts(&w), ["a1", "c1", "d1", "a2"]);
    lap_2_ends_the_run(&w).await;
}

/// Reached before the lap opens, the cap parks the Run again on each Resume.
#[tokio::test]
async fn a_lap_the_cap_held_does_not_start_on_resume() {
    let w = c_and_d_at_work().await;
    end(&w, false, "d", 1, "PASS").await;
    assert!(end(&w, false, "c", 1, "FAIL").await.is_empty());
    assert!(parked_on_the_budget(&w));

    command(&w, serde_json::json!({ "kind": "resume_run" })).await;

    assert!(parked_on_the_budget(&w));
    assert_eq!(starts(&w), ["a1", "c1", "d1"]);
}

/// The Run of `edges`, its cap of $3 reached: `d` asked for a lap it refuses, the
/// others of `first` ended lap 1 before.
async fn refused_lap(edges: &[Edge], nodes: &str, members: &str, first: &[&str]) -> World {
    let loops = format!(
        "  - {{ id: l, kind: bounded, members: [{members}], max_iter: 5, max_cost_usd: 3 }}\n"
    );
    let w = launch(&yaml_of(edges, nodes, &loops)).await;
    *w.disk.price.lock().unwrap() = Some(1.0);
    for node in first {
        end(&w, false, node, 1, "NONE").await;
    }
    end(&w, false, "d", 1, "FAIL").await;
    assert!(parked_on_the_budget(&w));
    w
}

/// The Retry of `node` lifts the wait of the Run.
async fn retried(w: &World, node: &str) {
    let retry = RetryNode {
        run_id: "r1".into(),
        node_id: node.into(),
        iter: None,
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
    assert_eq!(answer.status(), 200);
    settle().await;
    assert_eq!(state(w, "r1").status, RunStatus::Running);
}

/// `c`, retried, asks for nothing: the Run waits for the same answer again, with
/// nobody at work.
#[tokio::test]
async fn a_member_retried_beside_a_lap_the_cap_refuses_leaves_the_run_on_the_budget() {
    for sweep_first in [false, true] {
        let w = refused_lap(&TWO_WAYS_BACK, "a, c, d", "a, c, d", &["a", "c"]).await;
        retried(&w, "c").await;
        end(&w, sweep_first, "c", 1, "NONE").await;
        assert_eq!(state(&w, "r1").status, RunStatus::AwaitingUser);
        assert!(parked_on_the_budget(&w));
        assert_eq!(starts(&w).last().unwrap(), "c1", "no lap past the cap");
    }
}

/// `s` runs beside the loop: its way to `End` does not answer for the loop.
#[tokio::test]
async fn a_node_retried_beside_a_loop_the_cap_stops_leaves_the_run_on_the_budget() {
    let edges = [&TWO_WAYS_BACK[..], &[("start", "s", ""), ("s", "end", "")]].concat();
    for sweep_first in [false, true] {
        let w = refused_lap(&edges, "a, c, d, s", "a, c, d", &["s", "a", "c"]).await;
        retried(&w, "s").await;
        end(&w, sweep_first, "s", 2, "x").await;
        assert_eq!(state(&w, "r1").status, RunStatus::AwaitingUser);
        assert!(parked_on_the_budget(&w));
    }
}

/// `c`, retried at work, was the last one the join `j` waited for: `j` runs, and
/// leads to `End`.
#[tokio::test]
async fn a_join_released_beside_a_lap_the_cap_refuses_runs_before_the_run_waits() {
    let edges = [
        ("start", "a", ""),
        ("a", "b", ""),
        ("a", "c", ""),
        ("a", "d", ""),
        ("b", "j", ""),
        ("c", "j", "PASS"),
        ("d", "a", "FAIL"),
        ("j", "end", "PASS"),
    ];
    for sweep_first in [false, true] {
        let w = refused_lap(&edges, "a, b, c, d, j", "a, b, c, d, j", &["a", "b"]).await;
        retried(&w, "c").await;
        assert_eq!(end(&w, sweep_first, "c", 1, "NONE").await, ["j1"]);
        assert_eq!(state(&w, "r1").status, RunStatus::Running);
        end(&w, sweep_first, "j", 1, "PASS").await;
        assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    }
}
