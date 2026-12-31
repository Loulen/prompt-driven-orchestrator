//! The exit of a bounded loop keeps its `reason:` (CORE-665): out of laps or
//! closed by `end_region`, an exit edge into `End` that carries one halts the
//! Run on it, whatever the order of the edges in the YAML.

use super::convergence_tests::{node, DONE};
use super::*;
use crate::domain::state::{LoopState, NodeStatus, RunState};

type Fields = HashMap<String, serde_yaml::Value>;

const START_TO_BUILD: &str =
    "{ source: { node: start, port: user_prompt }, target: { node: build, port: task } }";
const START_TO_SIDE: &str =
    "{ source: { node: start, port: user_prompt }, target: { node: side, port: task } }";
const BUILD_TO_CHECK: &str =
    "{ source: { node: build, port: code }, target: { node: check, port: code } }";
const SIDE_TO_END: &str =
    "{ source: { node: side, port: out }, target: { node: end, port: result } }";
pub(super) const BACK: &str = "{ source: { node: check, port: review }, target: { node: build, port: review }, when: { verdict: { eq: FAIL } } }";

/// An exit `source -> target` taken on a FAIL from lap `from_lap` on.
pub(super) fn exit(source: &str, target: &str, from_lap: i64, reason: Option<&str>) -> String {
    let port = if source == "build" { "code" } else { "review" };
    let reason = reason.map_or(String::new(), |r| format!(", reason: \"{r}\""));
    format!(
        "{{ source: {{ node: {source}, port: {port} }}, target: {{ node: {target}, port: result }}, \
         when: {{ verdict: {{ eq: FAIL }}, iter: {{ gte: {from_lap} }} }}{reason} }}"
    )
}

/// `build -> check` in a loop, plus the edges a case adds, in its order.
pub(super) fn pipeline(edges: &[&str]) -> PipelineDef {
    let edges: String = [START_TO_BUILD, BUILD_TO_CHECK]
        .iter()
        .chain(edges)
        .map(|e| format!("  - {e}\n"))
        .collect();
    let yaml = format!(
        r#"
name: loop-exit-reason
nodes:
  - {{ id: start, name: Start, type: start, outputs: [{{ name: user_prompt }}] }}
  - {{ id: build, name: build, type: agent, outputs: [{{ name: code }}] }}
  - {{ id: check, name: check, type: agent, outputs: [{{ name: review }}] }}
  - {{ id: side, name: side, type: agent, outputs: [{{ name: out }}] }}
  - {{ id: escalate, name: escalate, type: agent, outputs: [{{ name: out }}] }}
  - {{ id: end, name: End, type: end, inputs: [{{ name: result }}] }}
edges:
{edges}loops:
  - {{ id: work_loop, kind: bounded, members: [build, check], max_iter: 2 }}
"#
    );
    pdo_pipeline::domain::pipeline::parse_pipeline(&yaml)
        .expect("fixture parses")
        .pipeline
}

/// The Run once both members settled lap `lap`; `closed` by `end_region`.
pub(super) fn at_lap(lap: i64, max_iter: i64, closed: bool) -> RunState {
    let laps: Vec<(i64, NodeStatus)> = (1..=lap).map(|i| (i, DONE)).collect();
    let mut s = RunState::new("run-1".into(), "loop-exit-reason".into());
    s.nodes.insert("build".into(), node("build", &laps));
    s.nodes.insert("check".into(), node("check", &laps));
    s.region_max_iter_overrides
        .insert("work_loop".into(), max_iter);
    s.loop_states.insert(
        "work_loop".into(),
        LoopState {
            loop_node_id: "work_loop".into(),
            current_iter: lap,
            max_iter,
            break_received: false,
            done: closed,
        },
    );
    s
}

fn fail() -> Fields {
    HashMap::from([("verdict".to_string(), "FAIL".into())])
}

/// What the Run does when `check` closes the lap on a FAIL.
fn on_fail(pipeline: &PipelineDef, s: &RunState) -> Vec<SchedulerAction> {
    evaluate_outgoing_edges_with_context(pipeline, s, "check", &HashMap::new(), &fail())
}

fn halt(message: &str) -> SchedulerAction {
    SchedulerAction::Halt {
        message: message.into(),
    }
}

/// Both edges out of `check` fire on the last lap: the region path and the
/// generic one each say how the Run ends, and they agree.
#[test]
fn the_exit_of_the_closing_member_ends_the_run_the_same_in_both_edge_orders() {
    let reason = Some("gave up after {iter} laps, {node-id} said {verdict}");
    let halted = |lap: i64| halt(&format!("gave up after {lap} laps, check said FAIL"));
    let out_of_laps = at_lap(2, 2, false);
    let closed = at_lap(1, 3, true);
    let cases = [
        ("out of laps", &out_of_laps, 2, reason, halted(2)),
        ("closed by hand", &closed, 1, reason, halted(1)),
        (
            "no reason",
            &out_of_laps,
            2,
            None,
            SchedulerAction::Complete,
        ),
    ];
    for (case, state, from_lap, reason, end) in cases {
        let exit = exit("check", "end", from_lap, reason);
        for edges in [[BACK, exit.as_str()], [exit.as_str(), BACK]] {
            assert_eq!(
                on_fail(&pipeline(&edges), state),
                vec![end.clone(), end.clone()],
                "{case}, edges {edges:?}"
            );
        }
    }
}

/// Only the region path routes the exit of a member that did not close the
/// lap: `{node-id}` is that member, the fields are the closing member's.
#[test]
fn the_exit_of_another_member_halts_on_its_rendered_reason() {
    let exit = exit(
        "build",
        "end",
        2,
        Some("{node-id} gave up at {iter}: {verdict}"),
    );
    assert_eq!(
        on_fail(&pipeline(&[BACK, &exit]), &at_lap(2, 2, false)),
        vec![halt("build gave up at 2: FAIL")]
    );
}

#[test]
fn a_reason_halts_at_once_while_an_end_without_one_waits_for_its_siblings() {
    let mut s = at_lap(2, 2, false);
    s.nodes
        .insert("side".into(), node("side", &[(1, NodeStatus::Running)]));
    for (reason, expected) in [(Some("gave up"), vec![halt("gave up")]), (None, vec![])] {
        let exit = exit("build", "end", 2, reason);
        let p = pipeline(&[START_TO_SIDE, SIDE_TO_END, BACK, &exit]);
        assert_eq!(on_fail(&p, &s), expected, "reason {reason:?}");
    }
}

/// Two exits into `End` fire and only the second has a reason: it wins, be the
/// other one of the same member or of the member that closed the lap.
#[test]
fn a_reason_is_not_lost_to_another_exit_into_end() {
    let with_reason = exit("build", "end", 2, Some("gave up"));
    for source in ["build", "check"] {
        let without = exit(source, "end", 2, None);
        assert_eq!(
            on_fail(
                &pipeline(&[&without, &with_reason, BACK]),
                &at_lap(2, 2, false)
            ),
            vec![halt("gave up")],
            "exit without a reason from {source}"
        );
    }
}

#[test]
fn an_exit_to_an_ordinary_node_still_spawns_it() {
    let exit = exit("check", "escalate", 2, None);
    assert_eq!(
        on_fail(&pipeline(&[BACK, &exit]), &at_lap(2, 2, false)),
        vec![SchedulerAction::Spawn {
            node_id: "escalate".into(),
            iter: 1
        }]
    );
}

#[test]
fn a_region_forced_to_end_completes_and_ignores_the_reason() {
    let mut s = at_lap(2, 2, false);
    s.forced_routes.insert("work_loop".into(), "end".into());
    let exit = exit("build", "end", 2, Some("gave up"));
    assert_eq!(
        on_fail(&pipeline(&[BACK, &exit]), &s),
        vec![SchedulerAction::Complete]
    );
}

#[test]
fn a_run_that_waits_for_its_started_nodes_halts_once_they_settled() {
    let exit = exit("check", "end", 2, Some("gave up"));
    let mut p = pipeline(&[START_TO_SIDE, BACK, &exit]);
    p.wait_for_started_nodes = true;
    let mut s = at_lap(2, 2, false);
    s.status = crate::domain::state::RunStatus::Running;
    s.nodes
        .insert("side".into(), node("side", &[(1, NodeStatus::Running)]));
    let by_node = HashMap::from([("check".to_string(), fail())]);

    assert_eq!(on_fail(&p, &s), vec![]);
    assert_eq!(end_reached_action(&p, &s, &by_node, &HashMap::new()), None);

    s.nodes.insert("side".into(), node("side", &[(1, DONE)]));
    assert_eq!(
        end_reached_action(&p, &s, &by_node, &HashMap::new()),
        Some(halt("gave up"))
    );
}

/// The last started node leads to `End` too, without a reason: the end it
/// reaches is the one the loop left on, not a completion.
#[test]
fn the_last_started_node_reaching_end_does_not_complete_over_a_deferred_reason() {
    for (reason, end) in [
        (Some("gave up"), halt("gave up")),
        (None, SchedulerAction::Complete),
    ] {
        let exit = exit("check", "end", 2, reason);
        let mut p = pipeline(&[START_TO_SIDE, SIDE_TO_END, BACK, &exit]);
        p.wait_for_started_nodes = true;
        let mut s = at_lap(2, 2, false);
        s.nodes.insert("side".into(), node("side", &[(1, DONE)]));
        let by_node = HashMap::from([("check".to_string(), fail())]);
        let none = HashMap::new();
        assert_eq!(
            evaluate_outgoing_edges_full(&p, &s, "side", &none, &none, &by_node),
            vec![end],
            "reason {reason:?}"
        );
    }
}

/// Pruning `side`, the last thing `End` waited for, replays both of the other
/// producers: the reason wins, whichever of the two sorts first.
#[test]
fn a_pruning_that_reaches_end_does_not_complete_over_a_deferred_reason() {
    let without = "{ source: { node: build, port: code }, target: { node: end, port: result } }";
    let with_reason = "{ source: { node: escalate, port: out }, target: { node: end, port: result }, reason: \"gave up\" }";
    let mut p = pipeline(&[without, with_reason, SIDE_TO_END]);
    p.loops.clear();
    p.wait_for_started_nodes = true;
    let mut s = RunState::new("run-1".into(), "loop-exit-reason".into());
    for id in ["build", "check", "escalate"] {
        s.nodes.insert(id.into(), node(id, &[(1, DONE)]));
    }
    let mut side = node("side", &[(1, NodeStatus::Skipped)]);
    side.pruned = true;
    s.nodes.insert("side".into(), side);

    let none = HashMap::new();
    assert_eq!(
        released_by_pruning(&p, &s, &["side".into()], &HashMap::new(), &none),
        vec![halt("gave up")]
    );
}

/// `p`, with « Attente des nœuds lancés », where `build` leaves the loop to
/// `End` though `check` closes the lap (CORE-669).
fn left_by_build(reason: Option<&str>, more: &[&str]) -> PipelineDef {
    let exit = exit("build", "end", 2, reason);
    let mut edges = vec![START_TO_SIDE, BACK, exit.as_str()];
    edges.extend(more);
    let mut p = pipeline(&edges);
    p.wait_for_started_nodes = true;
    p
}

/// The loop out of laps, `side` settled last, the Run `Running`.
fn left_then_side_settled(max_iter: i64) -> RunState {
    let mut s = at_lap(2, max_iter, false);
    s.status = crate::domain::state::RunStatus::Running;
    s.nodes.insert("side".into(), node("side", &[(1, DONE)]));
    s
}

/// How the Run ends once `side`, its last started node, completes: what the
/// completion asks for, else the end evaluated again after it.
fn end_after_side(p: &PipelineDef, s: &RunState) -> Vec<SchedulerAction> {
    let by_node = HashMap::from([("check".to_string(), fail())]);
    let none = HashMap::new();
    let actions = evaluate_outgoing_edges_full(p, s, "side", &none, &none, &by_node);
    if actions.is_empty() {
        return end_reached_action(p, s, &by_node, &none)
            .into_iter()
            .collect();
    }
    actions
}

const GAVE_UP: &str = "{node-id} gave up at lap {iter}: {verdict}";

#[test]
fn an_exit_of_another_member_deferred_by_the_wait_ends_the_run_as_the_loop_left_it() {
    for more in [vec![SIDE_TO_END], vec![]] {
        for (reason, end) in [
            (Some(GAVE_UP), halt("build gave up at lap 2: FAIL")),
            (None, SchedulerAction::Complete),
        ] {
            let p = left_by_build(reason, &more);
            assert_eq!(
                end_after_side(&p, &left_then_side_settled(2)),
                vec![end],
                "reason {reason:?}, side leads to {more:?}"
            );
        }
    }
}

#[test]
fn a_region_forced_to_end_while_side_works_completes_and_ignores_the_reason() {
    let mut s = left_then_side_settled(2);
    s.forced_routes.insert("work_loop".into(), "end".into());
    assert_eq!(
        end_after_side(&left_by_build(Some(GAVE_UP), &[]), &s),
        vec![SchedulerAction::Complete]
    );
}

/// A member that runs on some laps only stays behind: its back-edge asked for
/// a lap the region already took, and says nothing of how the loop left.
#[test]
fn the_old_back_edge_of_a_member_left_behind_ends_nothing() {
    let p = left_by_build(Some(GAVE_UP), &[]);
    let mut s = left_then_side_settled(2);
    s.loop_states.get_mut("work_loop").unwrap().done = true;
    s.nodes.insert("check".into(), node("check", &[(1, DONE)]));
    let by_node = HashMap::from([("check".to_string(), fail())]);
    assert_eq!(end_reached_action(&p, &s, &by_node, &HashMap::new()), None);
}

#[test]
fn the_forced_route_of_the_closing_member_replaces_the_exit_of_the_loop() {
    let p = left_by_build(Some(GAVE_UP), &[]);
    let mut s = left_then_side_settled(2);
    s.forced_routes.insert("check".into(), "escalate".into());
    let by_node = HashMap::from([("check".to_string(), fail())]);
    assert_eq!(end_reached_action(&p, &s, &by_node, &HashMap::new()), None);
}

#[test]
fn a_cap_raised_after_the_exit_was_deferred_ends_nothing_and_opens_the_next_lap() {
    let p = left_by_build(Some(GAVE_UP), &[]);
    let s = left_then_side_settled(3);
    let by_node = HashMap::from([("check".to_string(), fail())]);
    assert_eq!(end_reached_action(&p, &s, &by_node, &HashMap::new()), None);
    assert!(on_fail(&p, &s).contains(&SchedulerAction::Spawn {
        node_id: "build".into(),
        iter: 3
    }));
}
