//! A convergence fed by a collection whose branch is not taken (CORE-722): it
//! does not wait for a barrier that never fires, and still waits for one that can.

use super::convergence_tests::{node, pipeline, state, verdict, DONE};
use super::*;
use crate::domain::graph_resolver::ready_nodes;
use crate::domain::state::{NodeState, NodeStatus};

fn starts_summarizer(actions: &[SchedulerAction]) -> bool {
    actions
        .iter()
        .any(|a| matches!(a, SchedulerAction::Spawn { node_id, .. } if node_id == "summarizer"))
}

/// The collection never fanned out, `itemizer` in the given state: does the
/// PASS of the reviewer start summarizer, and does the sweep?
fn started_without_the_collection(itemizer: Option<NodeState>) -> (bool, bool) {
    let mut s = state(1, &[(1, DONE)], &[(1, DONE)]);
    s.collection_states.clear();
    s.nodes.remove("itemizer");
    if let Some(itemizer) = itemizer {
        s.nodes.insert("itemizer".into(), itemizer);
    }
    let routed = evaluate_outgoing_edges_full(
        &pipeline(),
        &s,
        "reviewer",
        &HashMap::new(),
        &verdict("PASS")["reviewer"],
        &verdict("PASS"),
    );
    // The sweep starts no node whose every plain feeder is pruned.
    s.nodes
        .insert("fallback".into(), node("fallback", &[(1, DONE)]));
    let swept = ready_nodes(&pipeline(), &s).contains(&"summarizer".to_string());
    (starts_summarizer(&routed), swept)
}

#[test]
fn a_collection_whose_branch_is_not_taken_holds_nothing() {
    let mut pruned = node("itemizer", &[(1, NodeStatus::Skipped)]);
    pruned.pruned = true;
    assert_eq!(started_without_the_collection(Some(pruned)), (true, true));
}

#[test]
fn a_collection_not_decided_yet_still_holds_the_convergence() {
    for itemizer in [None, Some(node("itemizer", &[(1, NodeStatus::Running)]))] {
        assert_eq!(started_without_the_collection(itemizer), (false, false));
    }
}

#[test]
fn a_collection_with_a_lap_left_holds_the_convergence_even_pruned() {
    let mut s = state(1, &[(1, DONE)], &[(1, DONE)]);
    let mut itemizer = node("itemizer", &[(1, DONE)]);
    itemizer.pruned = true;
    s.nodes.insert("itemizer".into(), itemizer);
    let fm = verdict("PASS");
    let routed = evaluate_outgoing_edges_full(
        &pipeline(),
        &s,
        "reviewer",
        &HashMap::new(),
        &fm["reviewer"],
        &fm,
    );
    assert!(!starts_summarizer(&routed), "{routed:?}");
}

/// `build -> check`, one lap, whose PASS leads to the collection, through
/// `relay`; `side` feeds `sum` too, and so does the loop's other way out.
const BEHIND_A_LOOP: &str = r#"
name: behind-a-loop
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: build, name: build, type: agent, outputs: [{ name: code }] }
  - { id: check, name: check, type: agent, outputs: [{ name: review }] }
  - { id: relay, name: relay, type: agent, outputs: [{ name: plan }] }
  - { id: work, name: work, type: agent, outputs: [{ name: out }] }
  - { id: side, name: side, type: agent, outputs: [{ name: out }] }
  - { id: sum, name: sum, type: agent, outputs: [{ name: total }] }
  - { id: give_up, name: give_up, type: agent, outputs: [{ name: note }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: build, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: side, port: task } }
  - { source: { node: build, port: code }, target: { node: check, port: code } }
  - { source: { node: check, port: review }, target: { node: build, port: review }, when: { verdict: { eq: FAIL } } }
  - { source: { node: check, port: review }, target: { node: relay, port: in }, when: { verdict: { eq: PASS } } }
  - { source: { node: relay, port: plan }, target: { node: work, port: plan } }
  - { source: { node: work, port: out }, target: { node: sum, port: parts } }
  - { source: { node: side, port: out }, target: { node: sum, port: more } }
  - { source: { node: sum, port: total }, target: { node: end, port: result } }
  - { source: { node: give_up, port: note }, target: { node: end, port: result } }
loops:
  - { id: lp, kind: bounded, members: [build, check], max_iter: 1 }
  - { id: fan, kind: collection, over: topics, members: [work] }
"#;

/// The loop ended its only lap on `check`'s `verdict`, what follows was skipped:
/// does the end of `side` start sum, and does the sweep?
fn started_behind_the_loop(
    yaml: &str,
    verdict: &str,
    forced: Option<(&str, &str)>,
) -> (bool, bool) {
    let pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(yaml)
        .unwrap()
        .pipeline;
    let mut s = crate::domain::state::RunState::new("run-1".into(), "p".into());
    for id in ["build", "check", "side"] {
        s.nodes.insert(id.into(), node(id, &[(1, DONE)]));
    }
    for id in ["relay", "work"] {
        let mut skipped = node(id, &[(1, NodeStatus::Skipped)]);
        skipped.pruned = true;
        s.nodes.insert(id.into(), skipped);
    }
    if let Some((from, to)) = forced {
        s.forced_routes.insert(from.into(), to.into());
    }
    let review = HashMap::from([("verdict".to_string(), verdict.into())]);
    let fm = HashMap::from([("check".to_string(), review)]);
    let vars = HashMap::new();
    let routed = evaluate_outgoing_edges_full(&pipeline, &s, "side", &vars, &HashMap::new(), &fm);
    let ready = dispatcher::compute_ready_to_spawn(&pipeline, &s);
    let swept = dispatcher::hold_pending_loop_exits(&pipeline, &s, ready, &fm, &vars);
    let is_sum = |id: &str| id == "sum";
    (
        routed
            .iter()
            .any(|a| matches!(a, SchedulerAction::Spawn { node_id, .. } if is_sum(node_id))),
        swept.iter().any(|r| is_sum(&r.node_id)),
    )
}

/// Out of laps on a refusal nobody routed, the loop may get one more, whose PASS
/// runs the items: sum waits for them.
#[test]
fn a_collection_behind_a_loop_out_of_laps_still_holds_the_convergence() {
    assert_eq!(
        started_behind_the_loop(BEHIND_A_LOOP, "FAIL", None),
        (false, false)
    );
}

/// Closed by `end_region`, the loop never laps again.
#[test]
fn a_collection_behind_a_closed_loop_may_not_be_taken_any_more() {
    let mut s = crate::domain::state::RunState::new("run-1".into(), "p".into());
    s.nodes.insert("check".into(), node("check", &[(1, DONE)]));
    let mut skipped = node("work", &[(1, NodeStatus::Skipped)]);
    skipped.pruned = true;
    s.nodes.insert("relay".into(), {
        let mut relay = skipped.clone();
        relay.node_id = "relay".into();
        relay
    });
    s.nodes.insert("work".into(), skipped);
    let pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(BEHIND_A_LOOP)
        .unwrap()
        .pipeline;
    let review = HashMap::from([("verdict".to_string(), "FAIL".into())]);
    let fm = HashMap::from([("check".to_string(), review)]);
    for (done, settled) in [(false, false), (true, true)] {
        s.loop_states.insert(
            "lp".into(),
            crate::domain::state::LoopState {
                loop_node_id: "lp".into(),
                current_iter: 1,
                max_iter: 1,
                break_received: false,
                done,
            },
        );
        let vars = HashMap::new();
        let laps = Laps::new(&pipeline, &s, &fm, &vars);
        assert_eq!(
            collection_settled(laps, &pipeline.loops[1], "work"),
            settled
        );
    }
}

/// The loop left by another way: no lap is to come, nothing is held.
#[test]
fn a_collection_behind_a_loop_that_left_holds_nothing() {
    let exhaustion_exit = BEHIND_A_LOOP.replace(
        "loops:\n",
        "  - { source: { node: check, port: review }, target: { node: give_up, port: in }, when: { iter: { gte: 1 } } }\nloops:\n",
    );
    for (yaml, verdict, forced) in [
        (exhaustion_exit.as_str(), "FAIL", None),
        (BEHIND_A_LOOP, "OTHER", None),
        (BEHIND_A_LOOP, "FAIL", Some(("lp", "give_up"))),
        (BEHIND_A_LOOP, "FAIL", Some(("check", "give_up"))),
    ] {
        assert_eq!(
            started_behind_the_loop(yaml, verdict, forced),
            (true, true),
            "{verdict} {forced:?}"
        );
    }
}

/// One more lap may run again what the loop alone held back: not what another
/// branch refused, nor what needs it.
#[test]
fn a_lap_takes_back_the_skips_of_what_it_may_lead_to() {
    let yaml = BEHIND_A_LOOP.replace(
        "id: work, name: work, type: agent,",
        "id: work, name: work, type: agent, inputs: [{ name: extra, required: true }],",
    );
    let refused = yaml.replace(
        "loops:\n",
        "  - { source: { node: side, port: out }, target: { node: work, port: extra }, when: { go: { eq: yes } } }\nloops:\n",
    );
    for (yaml, reopened) in [
        (BEHIND_A_LOOP, vec!["relay", "work"]),
        (refused.as_str(), vec!["relay"]),
    ] {
        let mut pipeline = pdo_pipeline::domain::pipeline::parse_pipeline(yaml)
            .unwrap()
            .pipeline;
        pipeline.loops[0].max_iter = Some(2.into());
        let mut s = crate::domain::state::RunState::new("run-1".into(), "p".into());
        for id in ["build", "check", "side"] {
            s.nodes.insert(id.into(), node(id, &[(1, DONE)]));
        }
        for id in ["relay", "work", "give_up"] {
            let mut skipped = node(id, &[(1, NodeStatus::Skipped)]);
            skipped.pruned = true;
            s.nodes.insert(id.into(), skipped);
        }
        let review = HashMap::from([("verdict".to_string(), "FAIL".into())]);
        let fm = HashMap::from([("check".to_string(), review)]);
        let of = |region| reopened_by_a_lap(&pipeline, &s, region, 2, &fm, &HashMap::new());
        assert_eq!(of("lp"), reopened);
        assert!(of("fan").is_empty(), "no lap of a collection");
    }
}
