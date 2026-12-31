//! A lap that started goes to its end, though its cap is lowered under it, or a
//! Retry before the loop opened it past the cap: the loop is out of laps after it.

use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::domain::state::RunStatus;

use crate::end_race::command;
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};

/// `gen` leads to the loop `a -> b -> c`, left for `d` on a PASS. `a`
/// leads to `opt` when it says GO, and `c` waits for it.
const EDGES: [Edge; 9] = [
    ("start", "gen", ""),
    ("gen", "a", ""),
    ("a", "b", ""),
    ("a", "opt", "GO"),
    ("b", "c", ""),
    ("opt", "c", ""),
    ("c", "a", "FAIL"),
    ("c", "d", "PASS"),
    ("d", "end", ""),
];
const LOOP: &str = "  - { id: l, kind: bounded, members: [a, b, opt, c], max_iter: 3 }\n";

fn cap(laps: i64) -> serde_json::Value {
    serde_json::json!({ "kind": "set_region_max_iter", "region_id": "l", "max_iter": laps })
}

/// The loop at work on lap 2, `opt` not run yet.
async fn at_lap_2(sweep_first: bool) -> World {
    let w = launch(&yaml_of(&EDGES, "gen, a, b, opt, c, d", LOOP)).await;
    end(&w, sweep_first, "gen", 1, "x").await;
    fails(&w, sweep_first, 1, "NO").await;
    assert_eq!(starts(&w).last().unwrap(), "a2");
    w
}

/// `lap` goes to its end on a FAIL, `a` having said `go`.
async fn fails(w: &World, sweep_first: bool, lap: i64, go: &str) {
    let at = |id: &str| format!("{id}{lap}");
    let after_a = end(w, sweep_first, "a", lap, go).await;
    if go == "GO" {
        assert_eq!(after_a, [at("b"), at("opt")]);
        end(w, sweep_first, "opt", lap, "x").await;
    } else {
        assert_eq!(after_a, [at("b")]);
    }
    assert_eq!(end(w, sweep_first, "b", lap, "x").await, [at("c")]);
    end(w, sweep_first, "c", lap, "FAIL").await;
}

/// The Run waits for the person, the loop out of laps after `lap`, for its usual
/// reason: no edge out of the loop is said to have fired.
fn assert_out_of_laps(w: &World, lap: i64) {
    let run = state(w, "r1");
    assert_eq!(run.status, RunStatus::AwaitingUser, "{:?}", kinds(w, "r1"));
    let code = run.awaiting_reason_code.as_deref();
    let reason = run.awaiting_reason.clone().unwrap_or_default();
    assert_eq!(code, Some("region_exhausted"), "{reason}");
    assert!(reason.contains("not fired"), "{reason}");
    assert!(!reason.contains("=> FIRED"), "{reason}");
    assert!(reason.contains(&format!("iter={lap}")) || reason.contains("verdict=FAIL"));
    let last = format!("a{lap}");
    assert_eq!(
        starts(w).iter().filter(|s| s.starts_with('a')).last(),
        Some(&last)
    );
}

#[tokio::test]
async fn a_lap_under_way_when_its_cap_is_lowered_goes_to_its_end() {
    for sweep_first in [false, true] {
        for go in ["NO", "GO"] {
            for lowered in [1, 2] {
                let w = at_lap_2(sweep_first).await;
                command(&w, cap(lowered)).await;
                assert_eq!(state(&w, "r1").status, RunStatus::Running);
                assert_eq!(state(&w, "r1").node_status("d"), None, "not skipped");

                fails(&w, sweep_first, 2, go).await;

                assert_out_of_laps(&w, 2);
            }
        }
    }
}

/// Lowered at any point of the lap: `b`, then `c`, at work.
#[tokio::test]
async fn a_cap_lowered_later_in_the_lap_does_not_cut_it_either() {
    let w = at_lap_2(false).await;
    assert_eq!(end(&w, false, "a", 2, "NO").await, ["b2"]);
    command(&w, cap(1)).await;
    assert_eq!(end(&w, false, "b", 2, "x").await, ["c2"]);
    command(&w, cap(1)).await;
    end(&w, false, "c", 2, "FAIL").await;
    assert_out_of_laps(&w, 2);
}

#[tokio::test]
async fn a_lap_past_its_lowered_cap_that_passes_leaves_the_loop() {
    let w = at_lap_2(false).await;
    command(&w, cap(1)).await;
    end(&w, false, "a", 2, "NO").await;
    end(&w, false, "b", 2, "x").await;

    assert_eq!(end(&w, false, "c", 2, "PASS").await, ["d1"]);

    end(&w, false, "d", 1, "x").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

/// Given laps again after that, the loop goes on from the lap it ended.
#[tokio::test]
async fn a_cap_raised_after_a_lap_past_it_opens_the_next_lap() {
    let w = at_lap_2(false).await;
    command(&w, cap(1)).await;
    fails(&w, false, 2, "NO").await;
    assert_out_of_laps(&w, 2);

    command(&w, cap(3)).await;

    assert_eq!(starts(&w).last().unwrap(), "a3");
}

/// The Retry of `gen` opens lap 3; the cap is lowered before `a` starts it, or
/// while it runs it.
#[tokio::test]
async fn a_lap_a_retry_before_the_loop_opened_past_the_cap_goes_to_its_end() {
    for sweep_first in [false, true] {
        for before_a in [true, false] {
            let w = at_lap_2(sweep_first).await;
            let retry = RetryNode {
                run_id: "r1".into(),
                node_id: "gen".into(),
                iter: None,
            };
            let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
            assert_eq!(answer.status(), 200);
            settle().await;
            let lap = state(&w, "r1").nodes["gen"].iter;
            if before_a {
                command(&w, cap(1)).await;
            }
            assert_eq!(end(&w, sweep_first, "gen", lap, "x").await, ["a3"]);
            command(&w, cap(1)).await;

            fails(&w, sweep_first, 3, "NO").await;

            assert_out_of_laps(&w, 3);
        }
    }
}
