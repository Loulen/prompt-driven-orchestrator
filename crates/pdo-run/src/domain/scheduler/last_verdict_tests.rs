//! The verdict a loop out of laps, or closed by hand, stopped on.

use std::collections::BTreeMap;

use super::loop_exit_reason_tests::{at_lap, exit, pipeline, BACK};
use super::*;
use crate::domain::state::RunStatus;

type Fields = HashMap<String, serde_yaml::Value>;

const TO_END: &str = "{ source: { node: check, port: review }, target: { node: end, port: result }, when: { verdict: { eq: PASS } } }";

fn parked(mut run: RunState, code: &str) -> RunState {
    run.status = RunStatus::AwaitingUser;
    run.awaiting_reason_code = Some(code.into());
    run.awaiting_region_id = Some("work_loop".into());
    run
}

fn wrote(fields: &[(&str, &str)]) -> HashMap<String, Fields> {
    let fields = fields.iter().map(|(k, v)| (k.to_string(), (*v).into()));
    HashMap::from([("check".to_string(), fields.collect())])
}

fn said(p: &PipelineDef, run: &RunState, wrote: &HashMap<String, Fields>) -> Vec<String> {
    let verdict: BTreeMap<_, _> = last_verdict(p, run, wrote, &HashMap::new());
    verdict.iter().map(|(k, v)| format!("{k}={v}")).collect()
}

/// Only what the edges read: neither the rest of the artifact nor the lap.
#[test]
fn it_is_what_the_closing_member_wrote_for_its_edges() {
    let from_lap = exit("check", "escalate", 9, None);
    let p = pipeline(&[BACK, TO_END, &from_lap]);
    let wrote = wrote(&[("verdict", "FAIL"), ("title", "Review 2")]);
    for (run, code) in [
        (at_lap(2, 2, false), "region_exhausted"),
        (at_lap(1, 3, true), "region_ended_unrouted"),
    ] {
        assert_eq!(said(&p, &parked(run, code), &wrote), ["verdict=FAIL"]);
    }
}

#[test]
fn a_field_named_with_its_output_is_said_without_it() {
    let back = BACK.replace("verdict:", "review.verdict:");
    let p = pipeline(&[&back]);
    let wrote = wrote(&[("verdict", "FAIL"), ("review.verdict", "FAIL")]);
    let run = parked(at_lap(2, 2, false), "region_exhausted");
    assert_eq!(said(&p, &run, &wrote), ["verdict=FAIL"]);
}

#[test]
fn a_run_that_waits_for_something_else_has_none() {
    let p = pipeline(&[BACK, TO_END]);
    let wrote = wrote(&[("verdict", "FAIL")]);
    for code in ["region_budget_exhausted", "unrouted"] {
        let run = parked(at_lap(2, 2, false), code);
        assert!(said(&p, &run, &wrote).is_empty(), "{code}");
    }
    assert!(said(&p, &at_lap(1, 2, false), &wrote).is_empty());
}
