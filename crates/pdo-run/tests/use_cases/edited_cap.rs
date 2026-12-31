//! « Edit for this run »: the laps a person writes in the pipeline of a Run whose
//! loop is out of laps start the next one, as `set_region_max_iter` does. And a
//! lap given with `bump_region` is one more than those already run.

use std::collections::HashMap;

use pdo_kernel::Actor;
use pdo_run::application::run_pipeline::SaveRunPipelineRequest;
use pdo_run::domain::state::RunStatus;

use crate::end_race::{cancel_run, command};
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};
use crate::surfaces::body;

const LOOP: [Edge; 6] = [
    ("start", "a", ""),
    ("start", "b", ""),
    ("a", "c", ""),
    ("c", "a", "FAIL"),
    ("c", "end", "PASS"),
    ("b", "end", ""),
];

/// The loop `a -> c` of `laps` laps, `b` beside it.
fn of_laps(laps: &str) -> String {
    let loops = format!("  - {{ id: l, kind: bounded, members: [a, c], max_iter: {laps} }}\n");
    yaml_of(&LOOP, "a, b, c", &loops)
}

fn with_variable(max_iter: &str, laps: i64) -> String {
    of_laps(max_iter).replace("nodes:\n", &format!("variables:\n  laps: {laps}\nnodes:\n"))
}

fn bump(laps: i64) -> serde_json::Value {
    serde_json::json!({ "kind": "bump_region", "region_id": "l", "additional_iter": laps })
}

/// `yaml` saved for the Run `r1`.
async fn save(w: &World, yaml: String) -> (u16, serde_json::Value) {
    let edited = SaveRunPipelineRequest {
        yaml,
        prompts: HashMap::new(),
    };
    let saved = w
        .runs
        .save_run_pipeline(&Actor::LocalOperator, "r1", edited);
    body(saved.await).await
}

async fn fail(w: &World, lap: i64) -> Vec<String> {
    end(w, false, "a", lap, "x").await;
    end(w, false, "c", lap, "FAIL").await
}

fn parked_on(w: &World) -> Option<String> {
    state(w, "r1").awaiting_reason_code
}

#[tokio::test]
async fn a_cap_raised_in_the_pipeline_starts_the_next_lap_of_a_loop_out_of_laps() {
    for (written, raised) in [("1", of_laps("2")), ("$laps", with_variable("$laps", 2))] {
        let w = launch(&with_variable(written, 1)).await;
        assert!(fail(&w, 1).await.is_empty());
        assert_eq!(parked_on(&w).as_deref(), Some("region_exhausted"));

        let (status, answer) = save(&w, raised).await;

        assert_eq!(status, 200, "{answer}");
        assert_eq!(starts(&w).last().unwrap(), "a2", "{written}");
        assert_eq!(state(&w, "r1").status, RunStatus::Running);
        assert!(fail(&w, 2).await.is_empty(), "no lap more than written");
        assert_eq!(parked_on(&w).as_deref(), Some("region_exhausted"));
    }
}

/// The laps given by hand before do not hide the number written after them.
#[tokio::test]
async fn a_cap_raised_in_the_pipeline_counts_after_laps_given_by_hand() {
    let w = launch(&of_laps("1")).await;
    fail(&w, 1).await;
    command(&w, bump(1)).await;
    fail(&w, 2).await;
    assert_eq!(parked_on(&w).as_deref(), Some("region_exhausted"));

    save(&w, of_laps("3")).await;

    assert_eq!(starts(&w).last().unwrap(), "a3");
}

/// Nothing starts for the rest of the pipeline, nor in a loop closed by hand, nor
/// in a Run its user cancelled.
#[tokio::test]
async fn only_a_loop_out_of_laps_goes_on() {
    let w = launch(&of_laps("1")).await;
    fail(&w, 1).await;
    let before = starts(&w);
    save(&w, of_laps("1").replace("name: laps", "name: other")).await;
    assert_eq!(starts(&w), before, "the cap did not change");

    let end_region = serde_json::json!({ "kind": "end_region", "region_id": "l" });
    command(&w, end_region).await;
    assert_eq!(parked_on(&w).as_deref(), Some("region_ended_unrouted"));
    let (status, answer) = save(&w, of_laps("2")).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(starts(&w), before, "closed");
    assert_eq!(parked_on(&w).as_deref(), Some("region_ended_unrouted"));

    let w = launch(&of_laps("1")).await;
    fail(&w, 1).await;
    command(&w, cancel_run()).await;
    save(&w, of_laps("2")).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Halted);
    assert_eq!(starts(&w), before, "cancelled");
}

/// While the loop works, the number written counts at the end of the lap.
#[tokio::test]
async fn a_cap_raised_in_the_pipeline_during_a_lap_starts_nothing_at_once() {
    let w = launch(&of_laps("1")).await;
    let before = starts(&w);
    save(&w, of_laps("2")).await;
    assert_eq!(starts(&w), before);
    assert_eq!(fail(&w, 1).await, ["a2"]);
}

/// The cap lowered under the lap in progress, the loop ends that lap; one more lap
/// is then the next one, not one that already ran.
#[tokio::test]
async fn a_lap_given_past_a_lowered_cap_is_one_more_lap() {
    let w = launch(&of_laps("3")).await;
    assert_eq!(fail(&w, 1).await, ["a2"]);
    let lowered =
        serde_json::json!({ "kind": "set_region_max_iter", "region_id": "l", "max_iter": 1 });
    command(&w, lowered).await;
    assert!(fail(&w, 2).await.is_empty());

    let answer = command(&w, bump(1)).await;

    assert_eq!(answer["spawned"][0]["iter"], 3, "{answer}");
    assert_eq!(state(&w, "r1").region_max_iter_overrides["l"], 3);
}
