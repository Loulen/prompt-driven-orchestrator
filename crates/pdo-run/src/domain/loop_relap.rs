//! The **relance de boucle** (CONTEXT.md › Loops): what a Retry of a node placed
//! before a bounded loop does to that loop.
//!
//! The loop goes on at lap `N + 1`, and the new pass may have as many laps as the
//! pass under way: its cap becomes `N` plus the cap in force less the laps played
//! before that pass. A cap changed by hand so counts (`set_region_max_iter`, the
//! number edited in the Run's pipeline). The laps are numbered after the ones
//! already played, whose files stay on disk (ADR-0011 addendum). A lap still at work at the
//! Retry is stopped: it never counts in the new laps.
//!
//! Pure: the pipeline, the projection before the Retry and the Retry's
//! invalidated downstream in, a [`RelapPlan`] out. The Retry appends it.

use std::collections::HashMap;

use pdo_pipeline::domain::pipeline::{LoopKind, LoopRegion, PipelineDef};

use crate::domain::event::Event;
use crate::domain::graph_resolver;
use crate::domain::run_cost::loop_cost::loop_window_start;
use crate::domain::scheduler::effective_region_max_iter;
use crate::domain::state::{NodeStatus, RunState};

/// One bounded region the Retry moves to its next lap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relap {
    pub region_id: String,
    /// The lap the region was on at the Retry (`N`).
    pub from_iter: i64,
    /// The lap its entry runs next (`N + 1`).
    pub iter: i64,
    /// Its new cap: `N` + the laps the pass under way was allowed.
    pub max_iter: i64,
}

/// What a Retry does to the bounded loops of its downstream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelapPlan {
    /// The regions moved to their next lap.
    pub relaps: Vec<Relap>,
    /// The members still at work, `(node, iter)`: stopped before the reset.
    pub to_stop: Vec<(String, i64)>,
    /// The members whose files the reset keeps: their next laps write the
    /// next `iter-*` folders, nothing collides.
    pub keep_artifacts: Vec<String>,
}

/// The laps `region` had played before the pass under way: the lap the last
/// relance left (`relap_from`), `0` when the loop was never relaunched.
pub fn laps_before_pass(events: &[Event], region: &LoopRegion) -> i64 {
    events
        .get(loop_window_start(events, region))
        .and_then(|e| e.payload.as_ref())
        .and_then(|p| p.get("relap_from"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
}

/// The plan of the Retry of `node_id`, whose invalidated downstream is
/// `downstream`. A region is covered when it is bounded, `node_id` is not one of
/// its members, its entry is in `downstream`, and it has started lap 1 (a
/// `loop_states` entry). A covered region is relapped only if its entry is in
/// the projection: absent, a previous Retry already opened the pending lap, and
/// two Retries in a row open one lap, not two. A region never entered is left
/// alone: it opens lap 1 as usual.
///
/// A Retry always gives one lap at least: a cap lowered to the laps played
/// before the pass, or under, would leave none, and the Run would stall.
pub fn plan(
    pipeline: &PipelineDef,
    run_state: &RunState,
    events: &[Event],
    node_id: &str,
    downstream: &[String],
    resolved_vars: &HashMap<String, serde_yaml::Value>,
) -> RelapPlan {
    let mut plan = RelapPlan::default();
    for region in &pipeline.loops {
        if region.kind != LoopKind::Bounded || region.members.iter().any(|m| m == node_id) {
            continue;
        }
        let Some(entry) = graph_resolver::region_entry(pipeline, &region.members) else {
            continue;
        };
        if !downstream.contains(&entry) {
            continue;
        }
        let Some(loop_state) = run_state.loop_states.get(region.id.as_str()) else {
            continue;
        };

        for member in &region.members {
            if !plan.keep_artifacts.contains(member) {
                plan.keep_artifacts.push(member.clone());
            }
            if let Some(n) = run_state.nodes.get(member.as_str()) {
                if matches!(n.status, NodeStatus::Running | NodeStatus::AwaitingUser) {
                    plan.to_stop.push((member.clone(), n.iter));
                }
            }
        }

        if run_state.nodes.contains_key(entry.as_str()) {
            let from_iter = loop_state.current_iter;
            let allowed = effective_region_max_iter(run_state, region, resolved_vars)
                - laps_before_pass(events, region);
            plan.relaps.push(Relap {
                region_id: region.id.clone(),
                from_iter,
                iter: from_iter + 1,
                max_iter: from_iter + allowed.max(1),
            });
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::{Event, EventKind};

    /// `gen`, then the loop `build`, `check` (3 laps at most), then `end`.
    const PIPELINE: &str = r#"
name: relap
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gen, name: gen, type: script, outputs: [{ name: spec }] }
  - { id: build, name: build, type: script, outputs: [{ name: code }] }
  - { id: check, name: check, type: script, outputs: [{ name: review }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: gen, port: task }
  - source: { node: gen, port: spec }
    target: { node: build, port: spec }
  - source: { node: build, port: code }
    target: { node: check, port: code }
  - source: { node: check, port: review }
    target: { node: build, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: check, port: review }
    target: { node: end, port: result }
    when: { verdict: { eq: PASS } }
loops:
  - { id: build_loop, kind: bounded, members: [build, check], max_iter: 3 }
"#;

    fn pipeline() -> PipelineDef {
        pdo_pipeline::domain::pipeline::parse_pipeline(PIPELINE)
            .unwrap()
            .pipeline
    }

    fn ev(
        kind: EventKind,
        node: Option<&str>,
        iter: Option<i64>,
        payload: serde_json::Value,
    ) -> Event {
        Event {
            id: None,
            run_id: "run-1".into(),
            ts: "t0".into(),
            kind,
            node_id: node.map(String::from),
            iter,
            payload: Some(payload),
        }
    }

    fn ran(events: &mut Vec<Event>, node: &str, iter: i64, done: bool) {
        events.push(ev(
            EventKind::NodeStarted,
            Some(node),
            Some(iter),
            serde_json::json!({}),
        ));
        if done {
            events.push(ev(
                EventKind::NodeCompleted,
                Some(node),
                Some(iter),
                serde_json::json!({}),
            ));
        }
    }

    fn lap_opened(events: &mut Vec<Event>, iter: i64, max_iter: i64, relap_from: Option<i64>) {
        let mut payload =
            serde_json::json!({ "loop_node_id": "build_loop", "iter": iter, "max_iter": max_iter });
        if let Some(from) = relap_from {
            payload["relap_from"] = serde_json::json!(from);
        }
        events.push(ev(EventKind::LoopIterStarted, None, None, payload));
    }

    /// The log of a Run at lap `lap`: `gen` done, `build` done at every lap,
    /// `check` done at every lap but the last, which ends only if `check_done`.
    fn at_lap(lap: i64, check_done: bool) -> Vec<Event> {
        let mut events = vec![ev(
            EventKind::RunStarted,
            None,
            None,
            serde_json::json!({ "pipeline_name": "relap" }),
        )];
        ran(&mut events, "gen", 1, true);
        for i in 1..=lap {
            lap_opened(&mut events, i, 3, None);
            ran(&mut events, "build", i, true);
            ran(&mut events, "check", i, i < lap || check_done);
        }
        events
    }

    fn state(events: &[Event]) -> RunState {
        crate::domain::projection::project(events).unwrap()
    }

    /// The plan of a Retry of `gen` on the Run `events` tells.
    fn retry_gen(events: &[Event]) -> RelapPlan {
        plan_from(events, &state(events), &HashMap::new())
    }

    fn plan_from(
        events: &[Event],
        run_state: &RunState,
        vars: &HashMap<String, serde_yaml::Value>,
    ) -> RelapPlan {
        let downstream = ["build", "check", "end"].map(String::from);
        plan(&pipeline(), run_state, events, "gen", &downstream, vars)
    }

    #[test]
    fn a_retry_during_lap_2_opens_lap_3_of_5_and_stops_the_live_member() {
        let plan = retry_gen(&at_lap(2, false));
        assert_eq!(
            plan.relaps,
            vec![Relap {
                region_id: "build_loop".into(),
                from_iter: 2,
                iter: 3,
                max_iter: 5,
            }]
        );
        assert_eq!(plan.to_stop, vec![("check".to_string(), 2)]);
        assert_eq!(plan.keep_artifacts, vec!["build", "check"]);
    }

    #[test]
    fn a_loop_that_ran_out_opens_lap_4_of_6() {
        let plan = retry_gen(&at_lap(3, true));
        assert_eq!(plan.relaps[0].iter, 4);
        assert_eq!(plan.relaps[0].max_iter, 6);
        assert!(plan.to_stop.is_empty());
    }

    /// What happens to the loop, one after the other. The Run starts at lap 1.
    enum Step {
        /// The next lap starts.
        Lap,
        /// The cap in force becomes this one: `--max`, or an edit of the Run's
        /// pipeline once a cap is in the log.
        Max(i64),
        /// `gen` is retried, and the loop's entry starts the lap this opens.
        Retry,
    }

    /// The lap each Retry opens, and its cap, as the log tells it at that moment.
    fn retries(steps: &[Step]) -> Vec<(i64, i64)> {
        let mut events = at_lap(1, true);
        let (mut lap, mut opened) = (1, Vec::new());
        for step in steps {
            match step {
                Step::Lap => {
                    lap += 1;
                    lap_opened(&mut events, lap, 3, None);
                    ran(&mut events, "build", lap, true);
                }
                Step::Max(cap) => events.push(max_iter_set(*cap)),
                Step::Retry => {
                    let relap = retry_gen(&events).relaps.remove(0);
                    assert_eq!(relap.from_iter, lap);
                    for node in ["build", "check", "end", "gen"] {
                        events.push(ev(
                            EventKind::NodeInvalidated,
                            Some(node),
                            None,
                            serde_json::json!({}),
                        ));
                    }
                    events.push(max_iter_set(relap.max_iter));
                    lap_opened(&mut events, relap.iter, relap.max_iter, Some(lap));
                    lap = relap.iter;
                    ran(&mut events, "build", lap, true);
                    opened.push((relap.iter, relap.max_iter));
                }
            }
        }
        opened
    }

    fn max_iter_set(cap: i64) -> Event {
        ev(
            EventKind::CommandIssued,
            None,
            None,
            serde_json::json!({
                "command": "set_region_max_iter", "region_id": "build_loop", "max_iter": cap,
            }),
        )
    }

    /// The new pass may have as many laps as the pass under way, whoever set its
    /// cap: `N` + (cap in force - laps played before the pass), one at least.
    #[test]
    fn a_pass_gets_the_laps_the_one_before_was_allowed() {
        use Step::{Lap, Max, Retry};
        type Case<'a> = (&'a str, &'a [Step], &'a [(i64, i64)]);
        let table: [Case; 9] = [
            ("3 laps, lap 2", &[Lap, Retry], &[(3, 5)]),
            (
                "again at lap 3: 6, not 8",
                &[Lap, Retry, Retry],
                &[(3, 5), (4, 6)],
            ),
            (
                "raised to 4 by hand, lap 2",
                &[Lap, Max(4), Retry],
                &[(3, 6)],
            ),
            (
                "raised to 7 after a Retry",
                &[Lap, Retry, Max(7), Retry],
                &[(3, 5), (4, 8)],
            ),
            (
                "two laps later",
                &[Lap, Retry, Lap, Lap, Max(7), Retry],
                &[(3, 5), (6, 10)],
            ),
            (
                "lowered to 2 by hand, lap 2",
                &[Lap, Max(2), Retry],
                &[(3, 4)],
            ),
            (
                "lowered after a Retry, to one lap",
                &[Lap, Retry, Max(3), Retry],
                &[(3, 5), (4, 4)],
            ),
            (
                "lowered to none: one at least",
                &[Lap, Retry, Max(2), Retry],
                &[(3, 5), (4, 4)],
            ),
            (
                "lowered under them: one at least",
                &[Lap, Retry, Max(1), Retry],
                &[(3, 5), (4, 4)],
            ),
        ];
        for (case, steps, expected) in table {
            assert_eq!(retries(steps), expected, "{case}");
        }
    }

    #[test]
    fn a_cap_given_by_a_variable_counts_like_a_number() {
        let vars = |n: i64| HashMap::from([("laps".to_string(), serde_yaml::Value::from(n))]);
        let yaml = PIPELINE.replace("max_iter: 3", "max_iter: $laps");
        let with_variable = pdo_pipeline::domain::pipeline::parse_pipeline(&yaml)
            .unwrap()
            .pipeline;
        let downstream = ["build", "check", "end"].map(String::from);
        let mut events = at_lap(2, true);
        let cap = |events: &[Event]| {
            let run_state = state(events);
            plan(
                &with_variable,
                &run_state,
                events,
                "gen",
                &downstream,
                &vars(4),
            )
            .relaps[0]
                .max_iter
        };
        assert_eq!(cap(&events), 6, "2 + 4");
        events.push(max_iter_set(7));
        assert_eq!(
            cap(&events),
            9,
            "the cap set by hand wins over the variable"
        );
    }

    /// A second Retry before the loop started again: the lap the first one
    /// opened stays the pending one.
    #[test]
    fn an_entry_already_reset_opens_no_lap() {
        let events = at_lap(2, true);
        let mut s = state(&events);
        s.nodes.remove("build");
        s.nodes.remove("check");
        let plan = plan_from(&events, &s, &HashMap::new());
        assert!(plan.relaps.is_empty());
        assert_eq!(plan.keep_artifacts, vec!["build", "check"]);
    }

    #[test]
    fn a_loop_never_entered_is_left_alone() {
        let events = at_lap(1, true);
        let mut s = state(&events);
        s.loop_states.clear();
        assert_eq!(
            plan_from(&events, &s, &HashMap::new()),
            RelapPlan::default()
        );
    }

    #[test]
    fn a_retry_of_a_member_is_not_a_relap() {
        let events = at_lap(2, false);
        let plan = plan(
            &pipeline(),
            &state(&events),
            &events,
            "build",
            &["check".to_string(), "end".to_string()],
            &HashMap::new(),
        );
        assert_eq!(plan, RelapPlan::default());
    }

    /// The relap's `loop_iter_started` reopens a loop `end_region` closed.
    #[test]
    fn a_relap_reopens_a_loop_ended_by_hand() {
        let mut events = vec![ev(
            EventKind::RunStarted,
            None,
            None,
            serde_json::json!({ "pipeline_name": "relap" }),
        )];
        events.push(ev(
            EventKind::CommandIssued,
            None,
            None,
            serde_json::json!({ "command": "end_region", "region_id": "build_loop" }),
        ));
        events.push(ev(
            EventKind::LoopIterStarted,
            None,
            None,
            serde_json::json!({ "loop_node_id": "build_loop", "iter": 3, "max_iter": 5, "relap_from": 2 }),
        ));
        let state = crate::domain::projection::project(&events).unwrap();
        let ls = &state.loop_states["build_loop"];
        assert!(!ls.done);
        assert_eq!((ls.current_iter, ls.max_iter), (3, 5));
    }
}
