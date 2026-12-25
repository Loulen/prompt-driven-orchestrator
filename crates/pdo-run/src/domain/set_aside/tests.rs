use super::*;
use crate::domain::event::{Event, EventKind};
use crate::domain::projection::project;
use crate::domain::state::NodeState;

fn node(id: &str, status: &str) -> NodeState {
    serde_json::from_value(serde_json::json!({
        "node_id": id, "status": status, "iter": 1, "started_at": null,
        "completed_at": null, "failure_reason": null, "iterations": [],
        "frontmatter_retries": 0, "frontmatter_violations": [], "missing_outputs": [],
        "pruned": false
    }))
    .unwrap()
}

pub(super) fn run(status: RunStatus, nodes: &[(&str, &str)]) -> RunState {
    let mut run = RunState::new("r".into(), "p".into());
    run.status = status;
    for (id, st) in nodes {
        run.nodes.insert(id.to_string(), node(id, st));
    }
    run
}

fn live(run: &RunState, resumes: bool) -> Vec<LiveNode> {
    live_nodes(run, |_, _, _| SessionFacts {
        resumes,
        ..SessionFacts::default()
    })
}

fn code(result: Result<Vec<(String, i64)>, SetAsideRefusal>) -> String {
    result.unwrap_err().code
}

#[test]
fn a_run_whose_live_nodes_all_await_you_is_set_aside_with_them() {
    let r = run(
        RunStatus::AwaitingUser,
        &[("a", "awaiting_user"), ("b", "completed")],
    );
    assert_eq!(
        check(&r, true, &live(&r, true)).unwrap(),
        vec![("a".into(), 1)]
    );
}

#[test]
fn each_refusal_has_its_stable_code() {
    let r = run(RunStatus::AwaitingUser, &[("a", "awaiting_user")]);
    assert_eq!(code(check(&r, false, &live(&r, true))), SET_ASIDE_EMBEDDED);
    assert_eq!(
        code(check(&r, true, &live(&r, false))),
        SET_ASIDE_CANNOT_RESUME
    );

    let working = run(
        RunStatus::Running,
        &[("a", "awaiting_user"), ("b", "running")],
    );
    let refused = check(&working, true, &live(&working, true)).unwrap_err();
    assert_eq!(refused.code, SET_ASIDE_NODE_WORKING);
    assert_eq!(refused.node_id.as_deref(), Some("b"));

    // A node that waits for a session slot would start as soon as one frees.
    let throttled = run(
        RunStatus::Running,
        &[("a", "awaiting_user"), ("b", "waiting")],
    );
    let refused = check(&throttled, true, &live(&throttled, true)).unwrap_err();
    assert_eq!(refused.code, SET_ASIDE_NODE_WORKING);
    assert_eq!(refused.node_id.as_deref(), Some("b"));

    let between = run(RunStatus::Running, &[("a", "completed")]);
    assert_eq!(
        code(check(&between, true, &live(&between, true))),
        SET_ASIDE_NODE_WORKING
    );

    let ended = run(RunStatus::Completed, &[("a", "completed")]);
    assert_eq!(code(check(&ended, true, &[])), SET_ASIDE_NOT_LIVE);

    let mut sandboxed = run(RunStatus::AwaitingUser, &[("a", "awaiting_user")]);
    sandboxed.sandbox = serde_json::from_value(serde_json::json!("full")).unwrap();
    assert_eq!(
        code(check(&sandboxed, true, &live(&sandboxed, true))),
        SET_ASIDE_SANDBOXED
    );
}

fn event(kind: EventKind, payload: serde_json::Value) -> Event {
    Event {
        id: None,
        run_id: "r".into(),
        ts: "2026-12-08T16:42:00Z".into(),
        kind,
        node_id: None,
        iter: None,
        payload: Some(payload),
    }
}

fn started() -> Vec<Event> {
    let mut events = vec![event(
        EventKind::RunStarted,
        serde_json::json!({ "pipeline_name": "p" }),
    )];
    let mut started = event(EventKind::NodeStarted, serde_json::json!({}));
    started.node_id = Some("a".into());
    started.iter = Some(1);
    let mut waits = event(
        EventKind::NodeAwaitingUser,
        serde_json::json!({ "cause": "declared", "message": "which colour?" }),
    );
    waits.node_id = Some("a".into());
    waits.iter = Some(1);
    events.extend([
        event(
            EventKind::RunAssigned,
            serde_json::json!({ "runner": "A", "runner_name": "aws-1" }),
        ),
        started,
        waits,
    ]);
    events
}

#[test]
fn a_set_aside_run_keeps_its_wait_gives_its_runner_back_and_keeps_an_answer() {
    let mut events = started();
    events.push(event(
        EventKind::RunSetAside,
        serde_json::json!({ "runner": "A", "runner_name": "aws-1", "nodes": [{ "node_id": "a", "iter": 1 }] }),
    ));
    let state = project(&events).unwrap();
    assert_eq!(state.status, RunStatus::AwaitingUser);
    assert_eq!(state.nodes["a"].status, NodeStatus::AwaitingUser);
    assert!(state.nodes["a"].set_aside);
    assert_eq!(state.affectation.runner, None);
    let aside = state.affectation.set_aside.clone().unwrap();
    assert_eq!(aside.runner_name.as_deref(), Some("aws-1"));
    assert_eq!(aside.phase, crate::domain::state::SetAsidePhase::SetAside);

    events.push(event(
        EventKind::RunResumeAsked,
        serde_json::json!({ "source": "reply", "answer": { "node_id": "a", "iter": 1, "text": "blue" } }),
    ));
    events.push(event(EventKind::RunResumeWaits, serde_json::json!({})));
    let aside = project(&events).unwrap().affectation.set_aside.unwrap();
    assert_eq!(aside.phase, crate::domain::state::SetAsidePhase::Waiting);
    assert_eq!(aside.answer_to("a").unwrap().text, "blue");

    events.push(event(
        EventKind::RunResuming,
        serde_json::json!({ "runner": "B", "runner_name": "aws-2" }),
    ));
    events.push(event(
        EventKind::RunAssigned,
        serde_json::json!({ "runner": "B", "runner_name": "aws-2", "resumed_from": "A" }),
    ));
    let state = project(&events).unwrap();
    assert_eq!(state.affectation.runner.as_deref(), Some("B"));
    assert_eq!(
        state.affectation.set_aside.unwrap().resuming_on.as_deref(),
        Some("aws-2")
    );

    events.push(event(
        EventKind::RunResumeDone,
        serde_json::json!({ "runner": "B", "runner_name": "aws-2", "took_ms": 18000, "nodes": ["a"] }),
    ));
    let state = project(&events).unwrap();
    assert!(state.affectation.set_aside.is_none());
    assert!(!state.nodes["a"].set_aside);
    let last = state.affectation.last_resume.unwrap();
    assert_eq!(last.from_name.as_deref(), Some("aws-1"));
    assert_eq!(last.runner_name.as_deref(), Some("aws-2"));
    assert_eq!(last.took_ms, Some(18000));
    assert_eq!(last.nodes, vec!["a".to_string()]);
}

#[test]
fn a_refused_reprise_leaves_the_run_set_aside_saying_why() {
    let mut events = started();
    events.push(event(
        EventKind::RunSetAside,
        serde_json::json!({ "runner": "A", "nodes": [{ "node_id": "a", "iter": 1 }] }),
    ));
    events.push(event(
        EventKind::RunResumeAsked,
        serde_json::json!({ "source": "resume" }),
    ));
    events.push(event(
        EventKind::RunResumeRefused,
        serde_json::json!({ "reason": "no Runner" }),
    ));
    let aside = project(&events).unwrap().affectation.set_aside.unwrap();
    assert_eq!(aside.phase, crate::domain::state::SetAsidePhase::SetAside);
    assert_eq!(aside.refusal.as_deref(), Some("no Runner"));
    assert_eq!(aside.resume_asked_at, None);
}

#[test]
fn a_reprise_that_waits_says_why_when_pdo_knows_better_than_full() {
    let mut events = started();
    events.push(event(
        EventKind::RunSetAside,
        serde_json::json!({ "runner": "A", "nodes": [{ "node_id": "a", "iter": 1 }] }),
    ));
    events.push(event(
        EventKind::RunResumeWaits,
        serde_json::json!({ "reason": "the Runner aws-1 it was given to drains" }),
    ));
    let aside = project(&events).unwrap().affectation.set_aside.unwrap();
    assert_eq!(
        aside.waits_because.as_deref(),
        Some("the Runner aws-1 it was given to drains")
    );

    // Full, this time: no reason any more.
    events.push(event(EventKind::RunResumeWaits, serde_json::json!({})));
    let aside = project(&events).unwrap().affectation.set_aside.unwrap();
    assert_eq!(aside.waits_because, None);

    events.push(event(
        EventKind::RunResumeWaits,
        serde_json::json!({ "reason": "drains" }),
    ));
    events.push(event(
        EventKind::RunResuming,
        serde_json::json!({ "runner": "B", "runner_name": "aws-2" }),
    ));
    let aside = project(&events).unwrap().affectation.set_aside.unwrap();
    assert_eq!(aside.waits_because, None);
}

#[test]
fn the_resumed_session_reads_where_it_went_then_the_answer_apart() {
    let with = resumed_message(Some("aws-1"), "aws-2", Some("blue"));
    assert!(with.starts_with("[pdo-runtime] "), "{with}");
    assert!(with.contains("Runner `aws-1` was given back"), "{with}");
    assert!(with.contains("resumes now on Runner `aws-2`"), "{with}");
    assert!(
        with.ends_with(&format!("\n\n{ANSWER_MARK}\nblue")),
        "{with}"
    );

    let same = resumed_message(Some("aws-1"), "aws-1", None);
    assert!(!same.contains("given back"), "{same}");
    assert!(same.contains("Nobody answered yet"), "{same}");
    assert!(!same.contains(ANSWER_MARK), "{same}");
}

#[test]
fn a_node_set_aside_that_leaves_its_wait_is_no_longer_set_aside() {
    let mut events = started();
    events.push(event(
        EventKind::RunSetAside,
        serde_json::json!({ "runner": "A", "nodes": [{ "node_id": "a", "iter": 1 }] }),
    ));
    let mut stopped = event(
        EventKind::NodeStopped,
        serde_json::json!({ "reason": "stopped_by_user" }),
    );
    stopped.node_id = Some("a".into());
    stopped.iter = Some(1);
    events.push(stopped);
    let state = project(&events).unwrap();
    assert!(!state.nodes["a"].set_aside);
    assert!(
        state.affectation.set_aside.is_some(),
        "the Run stays set aside"
    );
}

#[test]
fn a_node_answered_meanwhile_is_not_marked_and_a_run_that_ends_is_no_longer_set_aside() {
    let mut events = started();
    let mut resumed = event(
        EventKind::NodeResumed,
        serde_json::json!({ "source": "reply" }),
    );
    resumed.node_id = Some("a".into());
    resumed.iter = Some(1);
    events.push(resumed);
    events.push(event(
        EventKind::RunSetAside,
        serde_json::json!({ "runner": "A", "nodes": [{ "node_id": "a", "iter": 1 }] }),
    ));
    let state = project(&events).unwrap();
    assert!(!state.nodes["a"].set_aside, "it is at work again");

    events.push(event(EventKind::RunHalted, serde_json::json!({})));
    let state = project(&events).unwrap();
    assert!(state.affectation.set_aside.is_none());
}

#[test]
fn at_the_deadline_of_a_drain_a_node_at_work_is_cut_rather_than_refused() {
    let working = run(
        RunStatus::Running,
        &[("a", "awaiting_user"), ("b", "running"), ("c", "waiting")],
    );
    assert_eq!(
        code(check(&working, true, &live(&working, true))),
        SET_ASIDE_NODE_WORKING
    );
    // Before the deadline, the node at work is waited for; one waiting for a
    // session slot is not.
    assert_eq!(
        check_with(&working, true, &live(&working, true), Asking::Drain)
            .unwrap_err()
            .node_id
            .as_deref(),
        Some("b")
    );
    let nodes = check_with(&working, true, &live(&working, true), Asking::DrainCutting).unwrap();
    assert_eq!(
        nodes,
        vec![
            AsideNode {
                node_id: "a".into(),
                iter: 1,
                cut: false
            },
            AsideNode {
                node_id: "b".into(),
                iter: 1,
                cut: true
            },
        ]
    );
    // A node that cannot resume still holds the Run back.
    let refused =
        check_with(&working, true, &live(&working, false), Asking::DrainCutting).unwrap_err();
    assert_eq!(refused.code, SET_ASIDE_CANNOT_RESUME);
}

#[test]
fn a_drain_sets_aside_a_run_between_two_nodes_with_none() {
    let between = run(RunStatus::Running, &[("a", "completed"), ("b", "pending")]);
    assert_eq!(
        code(check(&between, true, &live(&between, true))),
        SET_ASIDE_NODE_WORKING
    );
    assert_eq!(
        check_with(&between, true, &live(&between, true), Asking::Drain).unwrap(),
        vec![]
    );
}

#[test]
fn a_node_cut_at_work_is_set_aside_still_running_and_named_cut() {
    let mut events = started();
    let mut running = event(EventKind::NodeStarted, serde_json::json!({}));
    running.node_id = Some("b".into());
    running.iter = Some(1);
    events.push(running);
    events.push(event(
        EventKind::RunSetAside,
        serde_json::json!({ "runner": "A", "runner_name": "aws-1", "nodes": [
            { "node_id": "a", "iter": 1 },
            { "node_id": "b", "iter": 1, "cut": true },
        ] }),
    ));
    let state = project(&events).unwrap();
    assert!(state.nodes["a"].set_aside);
    assert!(state.nodes["b"].set_aside);
    assert_eq!(state.nodes["b"].status, NodeStatus::Running);
    let aside = state.affectation.set_aside.unwrap();
    assert_eq!(aside.cut, vec!["b".to_string()]);
}

#[test]
fn a_session_cut_at_work_reads_that_its_last_command_may_have_been_cut() {
    let message = cut_message(Some("aws-1"), "aws-2");
    assert!(message.contains("Runner `aws-1`"), "{message}");
    assert!(message.contains("Runner `aws-2`"), "{message}");
    assert!(
        message.contains("last command may have been cut"),
        "{message}"
    );
    assert!(!message.contains(ANSWER_MARK));
}

/// Two items of one collection, by lap: each `laps` event on `item`.
fn collection(laps: &[(EventKind, i64)]) -> Vec<Event> {
    let mut opened = event(
        EventKind::CollectionStarted,
        serde_json::json!({ "region_id": "c", "total_items": 2, "entry": "item" }),
    );
    (opened.node_id, opened.iter) = (None, None);
    let mut events = vec![
        event(
            EventKind::RunStarted,
            serde_json::json!({ "pipeline_name": "p" }),
        ),
        opened,
    ];
    events.extend(laps.iter().map(|(kind, iter)| {
        let mut of_lap = event(kind.clone(), serde_json::json!({ "cause": "declared" }));
        of_lap.node_id = Some("item".into());
        of_lap.iter = Some(*iter);
        of_lap
    }));
    events
}

/// A node that reads `interrupted` for a dead item holds the Run back for the
/// one at work.
#[test]
fn a_drain_waits_for_the_item_at_work_beside_a_dead_one() {
    let log = collection(&[
        (EventKind::NodeStarted, 1),
        (EventKind::NodeStarted, 2),
        (EventKind::NodeInterrupted, 1),
    ]);
    let r = project(&log).unwrap();
    assert_eq!(r.nodes["item"].status, NodeStatus::Interrupted);
    let refused = check_with(&r, true, &live(&r, true), Asking::Drain).unwrap_err();
    assert_eq!(refused.code, SET_ASIDE_NODE_WORKING);
    assert_eq!(refused.node_id.as_deref(), Some("item"));
    let cut = check_with(&r, true, &live(&r, true), Asking::DrainCutting).unwrap();
    assert_eq!(
        cut.iter().map(|n| (n.iter, n.cut)).collect::<Vec<_>>(),
        vec![(2, true)]
    );
}

/// The item that waits is set aside, whichever it is.
#[test]
fn an_item_waiting_behind_a_completed_one_sets_its_node_aside() {
    let mut log = collection(&[
        (EventKind::NodeStarted, 1),
        (EventKind::NodeStarted, 2),
        (EventKind::NodeCompleted, 2),
        (EventKind::NodeAwaitingUser, 1),
    ]);
    let r = project(&log).unwrap();
    let nodes = check(&r, true, &live(&r, true)).unwrap();
    assert_eq!(nodes, vec![("item".into(), 1)]);
    let mut aside = event(
        EventKind::RunSetAside,
        serde_json::json!({ "runner": "A", "nodes": [{ "node_id": "item", "iter": 1 }] }),
    );
    (aside.node_id, aside.iter) = (None, None);
    log.push(aside);
    assert!(project(&log).unwrap().nodes["item"].set_aside);
}
