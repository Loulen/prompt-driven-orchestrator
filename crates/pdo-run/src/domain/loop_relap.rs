//! The **relance de boucle** (CONTEXT.md › Loops): what a Retry of a node placed
//! before a bounded loop does to that loop.
//!
//! The loop goes on at lap `N + 1` and its cap becomes `N` plus the declared
//! number of laps: the new span gets that number again, numbered after the laps
//! already played, whose files stay on disk (ADR-0011 addendum). A lap still at work at the
//! Retry is stopped: it never counts in the new laps.
//!
//! Pure: the pipeline, the projection before the Retry and the Retry's
//! invalidated downstream in, a [`RelapPlan`] out. The Retry appends it.

use std::collections::HashMap;

use pdo_pipeline::domain::pipeline::{LoopKind, PipelineDef};

use crate::domain::graph_resolver;
use crate::domain::state::{NodeStatus, RunState};

/// One bounded region the Retry moves to its next lap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relap {
    pub region_id: String,
    /// The lap the region was on at the Retry (`N`).
    pub from_iter: i64,
    /// The lap its entry runs next (`N + 1`).
    pub iter: i64,
    /// Its new cap (`N` + the declared `max_iter`).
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

/// The plan of the Retry of `node_id`, whose invalidated downstream is
/// `downstream`. A region is covered when it is bounded, `node_id` is not one of
/// its members, its entry is in `downstream`, and it has started lap 1 (a
/// `loop_states` entry). A covered region is relapped only if its entry is in
/// the projection: absent, a previous Retry already opened the pending lap, and
/// two Retries in a row open one lap, not two. A region never entered is left
/// alone: it opens lap 1 as usual.
pub fn plan(
    pipeline: &PipelineDef,
    run_state: &RunState,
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
            let declared =
                crate::domain::loop_region::resolve_region_max_iter(region, resolved_vars);
            plan.relaps.push(Relap {
                region_id: region.id.clone(),
                from_iter,
                iter: from_iter + 1,
                max_iter: from_iter + declared,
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

    /// The Run at lap `lap`: `gen` done, `build` done at every lap, `check`
    /// done at every lap but the last, which ends only if `check_done`.
    fn at_lap(lap: i64, check_done: bool) -> RunState {
        let mut events = vec![ev(
            EventKind::RunStarted,
            None,
            None,
            serde_json::json!({ "pipeline_name": "relap" }),
        )];
        ran(&mut events, "gen", 1, true);
        for i in 1..=lap {
            events.push(ev(
                EventKind::LoopIterStarted,
                None,
                None,
                serde_json::json!({ "loop_node_id": "build_loop", "iter": i, "max_iter": 3 }),
            ));
            ran(&mut events, "build", i, true);
            ran(&mut events, "check", i, i < lap || check_done);
        }
        crate::domain::projection::project(&events).unwrap()
    }

    fn downstream() -> Vec<String> {
        ["build", "check", "end"].map(String::from).to_vec()
    }

    #[test]
    fn a_retry_during_lap_2_opens_lap_3_of_5_and_stops_the_live_member() {
        let plan = plan(
            &pipeline(),
            &at_lap(2, false),
            "gen",
            &downstream(),
            &HashMap::new(),
        );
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
        let plan = plan(
            &pipeline(),
            &at_lap(3, true),
            "gen",
            &downstream(),
            &HashMap::new(),
        );
        assert_eq!(plan.relaps[0].iter, 4);
        assert_eq!(plan.relaps[0].max_iter, 6);
        assert!(plan.to_stop.is_empty());
    }

    #[test]
    fn a_second_retry_during_lap_3_opens_lap_4_of_6() {
        // The first Retry, during lap 2, had raised the cap to 5.
        let mut s = at_lap(3, false);
        s.region_max_iter_overrides.insert("build_loop".into(), 5);
        let plan = plan(&pipeline(), &s, "gen", &downstream(), &HashMap::new());
        assert_eq!((plan.relaps[0].iter, plan.relaps[0].max_iter), (4, 6));
    }

    #[test]
    fn the_declared_cap_is_read_not_a_live_raise() {
        let mut s = at_lap(2, true);
        s.region_max_iter_overrides.insert("build_loop".into(), 9);
        let plan = plan(&pipeline(), &s, "gen", &downstream(), &HashMap::new());
        assert_eq!(plan.relaps[0].max_iter, 5);
    }

    /// A second Retry before the loop started again: the lap the first one
    /// opened stays the pending one.
    #[test]
    fn an_entry_already_reset_opens_no_lap() {
        let mut s = at_lap(2, true);
        s.nodes.remove("build");
        s.nodes.remove("check");
        let plan = plan(&pipeline(), &s, "gen", &downstream(), &HashMap::new());
        assert!(plan.relaps.is_empty());
        assert_eq!(plan.keep_artifacts, vec!["build", "check"]);
    }

    #[test]
    fn a_loop_never_entered_is_left_alone() {
        let mut s = at_lap(1, true);
        s.loop_states.clear();
        let plan = plan(&pipeline(), &s, "gen", &downstream(), &HashMap::new());
        assert_eq!(plan, RelapPlan::default());
    }

    #[test]
    fn a_retry_of_a_member_is_not_a_relap() {
        let plan = plan(
            &pipeline(),
            &at_lap(2, false),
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
