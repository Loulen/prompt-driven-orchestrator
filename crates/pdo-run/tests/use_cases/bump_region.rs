//! `bump_region`: N more laps, whether the cap of the loop is a number, a
//! variable, or was set by hand; and they last beyond the command.

use pdo_run::domain::state::RunStatus;

use crate::end_race::command;
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};

const LOOP: [Edge; 4] = [
    ("start", "a", ""),
    ("a", "c", ""),
    ("c", "a", "FAIL"),
    ("c", "end", "PASS"),
];

fn bump(laps: i64) -> serde_json::Value {
    serde_json::json!({ "kind": "bump_region", "region_id": "l", "additional_iter": laps })
}

fn cap(laps: i64) -> serde_json::Value {
    serde_json::json!({ "kind": "set_region_max_iter", "region_id": "l", "max_iter": laps })
}

fn exhausted(w: &World) -> bool {
    state(w, "r1").awaiting_reason_code.as_deref() == Some("region_exhausted")
}

/// `lap` runs and fails. The lap that starts then, if any.
async fn fail(w: &World, lap: i64) -> Vec<String> {
    end(w, false, "a", lap, "x").await;
    end(w, false, "c", lap, "FAIL").await
}

/// The loop of one lap, exhausted, its cap written as `max_iter`.
async fn one_lap(max_iter: &str) -> World {
    let loops = format!("  - {{ id: l, kind: bounded, members: [a, c], max_iter: {max_iter} }}\n");
    let yaml =
        yaml_of(&LOOP, "a, c", &loops).replace("nodes:\n", "variables:\n  laps: 1\nnodes:\n");
    let w = launch(&yaml).await;
    assert!(fail(&w, 1).await.is_empty());
    assert!(exhausted(&w));
    w
}

#[tokio::test]
async fn an_exhausted_loop_runs_as_many_more_laps_as_the_bump_says() {
    for max_iter in ["1", "$laps"] {
        let w = one_lap(max_iter).await;

        let answer = command(&w, bump(2)).await;

        assert_eq!(answer["spawned"][0]["node_id"], "a", "{max_iter}: {answer}");
        assert_eq!(starts(&w).last().unwrap(), "a2");
        assert_eq!(fail(&w, 2).await, ["a3"], "{max_iter}");
        assert!(fail(&w, 3).await.is_empty(), "{max_iter}");
        assert!(exhausted(&w), "{max_iter}");
    }
}

#[tokio::test]
async fn two_bumps_add_up() {
    for max_iter in ["1", "$laps"] {
        let w = one_lap(max_iter).await;
        command(&w, bump(1)).await;
        command(&w, bump(1)).await;

        assert_eq!(fail(&w, 2).await, ["a3"], "{max_iter}");
        assert!(fail(&w, 3).await.is_empty(), "{max_iter}");
    }
}

#[tokio::test]
async fn a_bump_adds_to_the_cap_set_by_hand_and_a_cap_set_after_it_replaces_it() {
    let w = one_lap("1").await;
    command(&w, cap(2)).await;
    command(&w, bump(1)).await;
    assert_eq!(state(&w, "r1").region_max_iter_overrides["l"], 3);

    command(&w, cap(2)).await;

    assert!(fail(&w, 2).await.is_empty());
    assert!(exhausted(&w));
}

/// Given while the loop works, the laps count when it runs out.
#[tokio::test]
async fn a_bump_during_a_lap_counts_at_its_end() {
    let loops = "  - { id: l, kind: bounded, members: [a, c], max_iter: 1 }\n";
    let w = launch(&yaml_of(&LOOP, "a, c", loops)).await;
    command(&w, bump(1)).await;

    assert_eq!(fail(&w, 1).await, ["a2"]);
    end(&w, false, "a", 2, "x").await;
    end(&w, false, "c", 2, "PASS").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}
