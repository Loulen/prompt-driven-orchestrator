//! Two members of a loop end the same lap together: the one no edge reads finds
//! no way to `End`, the other one sends the loop to its next lap. The Run does
//! not wait for its user, whichever of the two is routed first: that lap may
//! lead to `End` (CORE-767).

use std::future::{poll_fn, Future};
use std::pin::pin;
use std::sync::Arc;
use std::task::Poll;

use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::RunStatus;
use tokio::sync::Notify;

use crate::end_race::send;
use crate::fakes::*;
use crate::loop_laps::{end, launch, log_end, route, starts, yaml_of, Edge};

/// `c` leads to `End` on PASS, `d` asks for another lap on FAIL. At lap 1 `c`
/// says FAIL, which none of its edges reads. Its way back, on REDO, never fires:
/// without one, `c` would not run lap 2.
const ONE_EXITS_ONE_LOOPS: [Edge; 6] = [
    ("start", "a", ""),
    ("a", "c", ""),
    ("a", "d", ""),
    ("c", "end", "PASS"),
    ("c", "a", "REDO"),
    ("d", "a", "FAIL"),
];

/// The same, with `z` between the loop and `End`.
const A_NODE_AFTER_THE_LOOP: [Edge; 7] = [
    ("start", "a", ""),
    ("a", "c", ""),
    ("a", "d", ""),
    ("c", "z", "PASS"),
    ("c", "a", "REDO"),
    ("d", "a", "FAIL"),
    ("z", "end", ""),
];

async fn launched(edges: &[Edge], nodes: &str) -> World {
    let looped = "  - { id: l, kind: bounded, members: [a, c, d], max_iter: 3 }\n";
    launch(&yaml_of(edges, nodes, looped)).await
}

/// `c` and `d` at work on lap 1.
async fn c_and_d_at_work(edges: &[Edge], nodes: &str) -> World {
    let w = launched(edges, nodes).await;
    assert_eq!(end(&w, false, "a", 1, "x").await, ["c1", "d1"]);
    w
}

/// Both ends of lap 1 are in the log, none of them routed.
async fn lap_1_ended(edges: &[Edge], nodes: &str) -> World {
    let w = c_and_d_at_work(edges, nodes).await;
    log_end(&w, "c", 1, "FAIL").await;
    log_end(&w, "d", 1, "FAIL").await;
    w
}

/// Both routings decide on the same log, then write, `first` then `second`: each
/// waits for the admission lock held here, which serves its waiters in order.
/// `join!` polls them in order, and only that lock suspends a routing over the
/// fakes.
async fn route_together(w: &World, sweep_first: bool, first: &str, second: &str) {
    let writes = w.runs.admission_lock().lock().await;
    let before = kinds(w, "r1").len();
    tokio::join!(
        route(w, sweep_first, first),
        route(w, sweep_first, second),
        async {
            assert_eq!(kinds(w, "r1").len(), before, "nothing written yet");
            drop(writes);
        }
    );
}

fn waits_written(w: &World) -> usize {
    let kinds = kinds(w, "r1");
    let waits = kinds.iter().filter(|k| **k == EventKind::RunInterrupted);
    waits.count()
}

/// The Run completed, and never waited for its user.
fn assert_completed_without_a_wait(w: &World, order: &str) {
    let run = state(w, "r1");
    assert_eq!(
        (waits_written(w), run.status, run.awaiting_reason),
        (0, RunStatus::Completed, None),
        "{order}"
    );
}

/// Lap 2 runs, ends with PASS, and the Run with it.
async fn lap_2_ends_the_run(w: &World, order: &str) {
    assert_eq!(starts(w).last().unwrap(), "a2", "{order}");
    assert_eq!(end(w, false, "a", 2, "x").await, ["c2", "d2"], "{order}");
    end(w, false, "d", 2, "PASS").await;
    end(w, false, "c", 2, "PASS").await;
    assert_completed_without_a_wait(w, order);
}

/// Lap 2 ends with PASS, `z` runs, then the Run completes.
async fn lap_2_leads_to_z(w: &World, order: &str) {
    assert_eq!(end(w, false, "a", 2, "x").await, ["c2", "d2"], "{order}");
    end(w, false, "d", 2, "PASS").await;
    assert_eq!(end(w, false, "c", 2, "PASS").await, ["z1"], "{order}");
    end(w, false, "z", 1, "x").await;
    assert_completed_without_a_wait(w, order);
}

#[tokio::test]
async fn a_wait_decided_before_the_next_lap_opened_is_not_written_after_it() {
    for sweep_first in [false, true] {
        let w = lap_1_ended(&ONE_EXITS_ONE_LOOPS, "a, c, d").await;
        route_together(&w, sweep_first, "d", "c").await;
        lap_2_ends_the_run(&w, &format!("sweep_first={sweep_first}")).await;
    }
}

#[tokio::test]
async fn a_member_that_asked_for_the_next_lap_keeps_end_alive_until_it_opens() {
    for sweep_first in [false, true] {
        let w = lap_1_ended(&ONE_EXITS_ONE_LOOPS, "a, c, d").await;
        route(&w, sweep_first, "c").await;
        route(&w, sweep_first, "d").await;
        lap_2_ends_the_run(&w, &format!("one by one, sweep_first={sweep_first}")).await;

        let w = lap_1_ended(&ONE_EXITS_ONE_LOOPS, "a, c, d").await;
        route_together(&w, sweep_first, "c", "d").await;
        lap_2_ends_the_run(&w, &format!("together, sweep_first={sweep_first}")).await;
    }
}

#[tokio::test]
async fn a_node_after_the_loop_is_not_skipped_before_the_next_lap_opens() {
    for sweep_first in [false, true] {
        let w = lap_1_ended(&A_NODE_AFTER_THE_LOOP, "a, c, d, z").await;
        route(&w, sweep_first, "c").await;
        route(&w, sweep_first, "d").await;
        lap_2_leads_to_z(&w, &format!("sweep_first={sweep_first}")).await;
    }
}

/// `decides` runs until it has skipped `z`, if it does; `d` then opens lap 2
/// before that skip reaches the log.
async fn while_lap_2_opens(w: &World, decides: impl Future<Output = ()>) {
    let go = Arc::new(Notify::new());
    let skip_of_z = Some(("z".to_string(), 1));
    *w.store.held.lock().unwrap() = Some((EventKind::NodeCompleted, skip_of_z, go.clone()));
    tokio::join!(decides, async {
        route(w, false, "d").await;
        assert!(kinds(w, "r1").contains(&EventKind::LoopIterStarted));
        *w.store.held.lock().unwrap() = None;
        go.notify_one();
    });
}

#[tokio::test]
async fn a_node_after_the_loop_is_not_skipped_once_the_next_lap_opened() {
    for sweep_first in [false, true] {
        let w = lap_1_ended(&A_NODE_AFTER_THE_LOOP, "a, c, d, z").await;
        while_lap_2_opens(&w, route(&w, sweep_first, "c")).await;
        lap_2_leads_to_z(&w, &format!("sweep_first={sweep_first}")).await;
    }
}

/// The same skip, decided by the sweep alone: `c` was routed while `d` was still
/// at work, and no wait is in the way.
#[tokio::test]
async fn the_sweep_alone_does_not_skip_a_node_after_a_loop_that_goes_on() {
    let w = c_and_d_at_work(&A_NODE_AFTER_THE_LOOP, "a, c, d, z").await;
    end(&w, false, "c", 1, "FAIL").await;
    log_end(&w, "d", 1, "FAIL").await;
    let sweep = async {
        advance_run(&w.runs, "r1").await;
    };
    while_lap_2_opens(&w, sweep).await;
    lap_2_leads_to_z(&w, "sweep alone").await;
}

/// `c` ends while the routing of `a` still launches `d`, whose `NodeStarted` is
/// on its way into the log: for `c`, `d` never ran. The launch holds the
/// admission lock, so the wait of `c` comes after it.
#[tokio::test]
async fn a_member_that_ends_while_its_sibling_is_launched_does_not_park_the_run() {
    let w = launched(&ONE_EXITS_ONE_LOOPS, "a, c, d").await;
    let go = Arc::new(Notify::new());
    let launch_of_d = Some(("d".to_string(), 1));
    *w.store.held.lock().unwrap() = Some((EventKind::NodeStarted, launch_of_d, go.clone()));
    tokio::join!(end(&w, false, "a", 1, "x"), async {
        while starts(&w) != ["a1", "c1"] {
            tokio::task::yield_now().await;
        }
        log_end(&w, "c", 1, "FAIL").await;
        let mut routing = pin!(route(&w, false, "c"));
        // Once, as far as the lock: its decision is taken.
        poll_fn(|cx| {
            assert!(routing.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        assert_eq!(starts(&w), ["a1", "c1"]);
        *w.store.held.lock().unwrap() = None;
        go.notify_one();
        routing.await;
    });
    end(&w, false, "d", 1, "FAIL").await;
    lap_2_ends_the_run(&w, "c ends before d is launched").await;
}

/// A route forced from `d` to `target` is in the log, nothing follows yet.
fn log_forced_route(w: &World, target: &str) {
    let mut forced = event("r1", EventKind::CommandIssued, None);
    forced.payload = Some(serde_json::json!({
        "command": "force_route", "from": "d", "target": target
    }));
    w.store.events.lock().unwrap().push(forced);
}

/// Nobody asks for another lap, but a person routes `d` to `End` while the wait
/// is about to be written.
#[tokio::test]
async fn a_route_forced_before_the_wait_is_written_keeps_the_run_going() {
    let w = c_and_d_at_work(&ONE_EXITS_ONE_LOOPS, "a, c, d").await;
    log_end(&w, "d", 1, "PASS").await;
    log_end(&w, "c", 1, "FAIL").await;
    let writes = w.runs.admission_lock().lock().await;
    tokio::join!(route(&w, false, "c"), async {
        log_forced_route(&w, "end");
        drop(writes);
    });
    assert_completed_without_a_wait(&w, "route forced meanwhile");
}

/// Control: each one is routed before the next one ends.
#[tokio::test]
async fn members_that_end_one_after_the_other_go_on_to_the_next_lap() {
    for sweep_first in [false, true] {
        for (first, second) in [("c", "d"), ("d", "c")] {
            let order = format!("{first} then {second}, sweep_first={sweep_first}");
            let w = c_and_d_at_work(&ONE_EXITS_ONE_LOOPS, "a, c, d").await;
            end(&w, sweep_first, first, 1, "FAIL").await;
            end(&w, sweep_first, second, 1, "FAIL").await;
            lap_2_ends_the_run(&w, &order).await;
        }
    }
}

/// Control: nobody asks for another lap, the Run does wait, once.
#[tokio::test]
async fn a_lap_that_leads_nowhere_waits_for_the_user() {
    for (first, second) in [("c", "d"), ("d", "c")] {
        let w = c_and_d_at_work(&ONE_EXITS_ONE_LOOPS, "a, c, d").await;
        log_end(&w, "c", 1, "FAIL").await;
        log_end(&w, "d", 1, "PASS").await;
        route_together(&w, false, first, second).await;
        let run = state(&w, "r1");
        assert_eq!(
            (waits_written(&w), run.status),
            (1, RunStatus::AwaitingUser),
            "{first} then {second}"
        );
        assert_eq!(run.awaiting_reason_code.as_deref(), Some("unrouted"));
        let reason = run.awaiting_reason.unwrap();
        let expected = format!("unrouted: node '{first}' (iter 1)");
        assert!(reason.starts_with(&expected), "{reason}");
    }
}

fn assert_waits_on_lap_1(w: &World) {
    let run = state(w, "r1");
    assert_eq!(starts(w), ["a1", "c1", "d1"]);
    assert_eq!(
        (run.status, run.awaiting_reason_code.as_deref()),
        (RunStatus::AwaitingUser, Some("unrouted"))
    );
}

/// The nodes after the entry already ran in this lap: a route forced there comes
/// too late, and the Run goes on waiting.
#[tokio::test]
async fn a_route_forced_to_the_entry_is_refused_and_the_run_still_waits() {
    let w = c_and_d_at_work(&ONE_EXITS_ONE_LOOPS, "a, c, d").await;
    end(&w, false, "c", 1, "FAIL").await;
    end(&w, false, "d", 1, "PASS").await;
    assert_waits_on_lap_1(&w);
    let forced = serde_json::json!({ "kind": "force_route", "from": "d", "target": "a" });
    let (status, answer) = send(&w, forced).await.await.unwrap();
    assert_eq!(
        (status, &answer["error"]),
        (409, &serde_json::json!("next_node_already_ran"))
    );
    assert_waits_on_lap_1(&w);
}

/// The same route, already in the log of a Run begun before that refusal: it
/// replaces the edge back of `d` and opens no lap, so the Run waits.
#[tokio::test]
async fn a_route_forced_to_the_entry_does_not_pass_for_a_lap_asked_for() {
    let w = c_and_d_at_work(&ONE_EXITS_ONE_LOOPS, "a, c, d").await;
    log_end(&w, "d", 1, "PASS").await;
    log_end(&w, "c", 1, "FAIL").await;
    log_forced_route(&w, "a");
    route(&w, false, "c").await;
    assert_waits_on_lap_1(&w);
}
