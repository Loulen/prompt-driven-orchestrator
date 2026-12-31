//! The operator's skip of a node that ended without its result (CORE-658):
//! stopped or interrupted, it is skipped at once, whatever the other nodes of
//! the Run do. A mark done of such a node is refused, for its true reason
//! (CORE-723). And the end of a node by the operator (a skip, a mark done) whose
//! request is abandoned: the Run goes on all the same.

use std::sync::Arc;
use std::time::Duration;

use axum::body::to_bytes;
use pdo_kernel::Actor;
use pdo_run::application::commands::RunCommandRequest;
use pdo_run::application::complete_node::CompleteNode;
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::application::scheduler::stall::{reconcile_run_level_stall, StallPass};
use pdo_run::application::stop_node::StopNode;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::fakes::*;

/// `start → a, b → c → end`.
const JOIN: &str = r#"name: join-lab
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: a, name: A, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: b, name: B, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: c, name: C, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: a, port: task }
  - source: { node: start, port: user_prompt }
    target: { node: b, port: task }
  - source: { node: a, port: out }
    target: { node: c, port: from_a }
  - source: { node: b, port: out }
    target: { node: c, port: from_b }
  - source: { node: c, port: out }
    target: { node: end, port: result }
"#;

/// `gen` fans `item` out over its `topics`, then `last → end`.
const FAN_OUT: &str = r#"name: fan-out-lab
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gen, name: Gen, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: item, name: Item, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: last, name: Last, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: gen, port: task }
  - source: { node: gen, port: out }
    target: { node: item, port: in }
  - source: { node: item, port: out }
    target: { node: last, port: in }
  - source: { node: last, port: out }
    target: { node: end, port: result }
loops:
  - { id: fan, kind: collection, over: topics, members: [item] }
"#;

/// The Run `r1` of `yaml`, its first nodes working.
async fn started(yaml: &str) -> World {
    let w = world();
    seed_frozen(&w, "r1", yaml).await;
    advance_run(&w.runs, "r1").await;
    w
}

async fn stop(w: &World, node_id: &str) {
    let stop = StopNode {
        run_id: "r1".into(),
        node_id: node_id.into(),
    };
    let answer = w.runs.stop_node(&Actor::LocalOperator, stop).await;
    assert_eq!(answer.status(), 200, "stop of {node_id} refused");
    assert_eq!(status(w, node_id), Some(NodeStatus::Stopped));
}

/// The session of `node_id` died.
async fn interrupt(w: &World, node_id: &str) {
    let mut died = event("r1", EventKind::NodeInterrupted, Some(node_id));
    died.payload = Some(serde_json::json!({ "reason": "session_died: gone" }));
    w.runs.append_event().execute(&died).await.unwrap();
}

/// `node_id`'s agent completes `iter` with `content` on its `out` port.
async fn complete(w: &World, node_id: &str, iter: i64, content: &str) {
    let dir = worktree(w, "r1")
        .join(".pdo/artifacts")
        .join(node_id)
        .join(format!("iter-{iter}/out"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("output.md"), content).unwrap();
    let done = CompleteNode {
        run_id: "r1".into(),
        node_id: node_id.into(),
        iter,
        auto: false,
    };
    let answer = w.runs.complete_node(&Actor::LocalOperator, done).await;
    assert_eq!(answer.status(), 200, "completion of {node_id} refused");
    settle().await;
}

/// Run the command `json`: its HTTP status and its body.
async fn command(w: &World, json: serde_json::Value) -> (u16, serde_json::Value) {
    let request: RunCommandRequest = serde_json::from_value(json).unwrap();
    let answer = w
        .runs
        .run_command(&Actor::LocalOperator, "r1".into(), request)
        .await;
    let status = answer.status().as_u16();
    let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
    settle().await;
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn skip(w: &World, node_id: &str, iter: i64) {
    let skip = serde_json::json!({ "kind": "skip_node", "node_id": node_id, "iter": iter });
    let (status, body) = command(w, skip).await;
    assert_eq!(status, 200, "skip of {node_id} refused: {body}");
}

/// The Run is cancelled, its live nodes stopped.
async fn cancel(w: &World) {
    let (code, body) = command(w, serde_json::json!({ "kind": "cancel_run" })).await;
    assert_eq!(code, 200, "cancel refused: {body}");
    assert_eq!(state(w, "r1").status, RunStatus::Halted);
}

/// Marking lap 1 of `node_id` done is refused with `message`, and changes
/// neither the Run nor its log.
async fn mark_done_is_refused(w: &World, node_id: &str, message: &str) {
    let (before, run) = (kinds(w, "r1"), state(w, "r1").status);
    let mark = serde_json::json!({ "kind": "mark_node_done", "node_id": node_id, "iter": 1 });
    let (code, body) = command(w, mark).await;
    assert_eq!(code, 409, "{body}");
    assert_eq!(body["error"], "completion_rejected");
    assert_eq!(body["message"], message);
    assert_eq!(kinds(w, "r1"), before, "a refusal writes nothing");
    assert_eq!(state(w, "r1").status, run);
}

fn status(w: &World, node_id: &str) -> Option<NodeStatus> {
    state(w, "r1").nodes.get(node_id).map(|n| n.status.clone())
}

/// The session of lap `iter` of `node_id` is alive.
fn alive(w: &World, node_id: &str, iter: i64) -> bool {
    let session = format!("pdo-r1-{node_id}-iter-{iter}");
    w.tmux.live.lock().unwrap().contains(&session)
}

/// Whether the log holds the command `name`.
fn issued(w: &World, name: &str) -> bool {
    w.store.events.lock().unwrap().iter().any(|e| {
        e.kind == EventKind::CommandIssued
            && e.payload.as_ref().is_some_and(|p| p["command"] == name)
    })
}

#[tokio::test]
async fn a_stopped_node_is_skipped_while_another_works_and_the_run_goes_on() {
    let w = started(JOIN).await;
    stop(&w, "a").await;

    let (code, body) = command(
        &w,
        serde_json::json!({
            "kind": "skip_node", "node_id": "a", "iter": 1, "overrides": { "out": "by hand" }
        }),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(status(&w, "a"), Some(NodeStatus::Skipped));
    assert_eq!(status(&w, "b"), Some(NodeStatus::Running));
    assert_eq!(status(&w, "c"), None, "c waits for b");

    complete(&w, "b", 1, "b\n").await;
    assert_eq!(status(&w, "c"), Some(NodeStatus::Running));
    let given = worktree(&w, "r1").join(".pdo/artifacts/a/iter-1/out/output.md");
    assert_eq!(std::fs::read_to_string(given).unwrap(), "by hand");
    let prompt =
        std::fs::read_to_string(worktree(&w, "r1").join(".pdo/prompts/c-iter-1.md")).unwrap();
    assert!(prompt.contains("a/iter-1/out/output.md"), "{prompt}");

    complete(&w, "c", 1, "c\n").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    assert!(!kinds(&w, "r1").contains(&EventKind::RunInterrupted));
    assert!(!issued(&w, "reopen_run"));
}

const A_IS_STOPPED: &str = "node a iter 1 is Stopped: cannot complete";
const A_IS_INTERRUPTED: &str = "node a iter 1 is Interrupted: cannot complete";

fn never_started(node_id: &str) -> String {
    format!("node {node_id} iter 1 was never started (no node_started event): cannot complete")
}

#[tokio::test]
async fn a_stopped_node_is_not_marked_done() {
    let w = started(JOIN).await;
    stop(&w, "a").await;
    mark_done_is_refused(&w, "a", A_IS_STOPPED).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Running);
}

#[tokio::test]
async fn a_node_stopped_by_the_cancel_of_its_run_is_not_marked_done() {
    let w = started(JOIN).await;
    cancel(&w).await;
    assert_eq!(status(&w, "a"), Some(NodeStatus::Stopped));
    mark_done_is_refused(&w, "a", A_IS_STOPPED).await;
    mark_done_is_refused(&w, "c", &never_started("c")).await;
}

#[tokio::test]
async fn a_stopped_node_is_not_marked_done_once_its_run_is_parked() {
    let w = started(JOIN).await;
    stop(&w, "a").await;
    complete(&w, "b", 1, "b\n").await;
    reconcile_run_level_stall(&w.runs, "r1", StallPass::Live).await;
    let parked = state(&w, "r1");
    assert_eq!(parked.awaiting_reason_code.as_deref(), Some("run_stalled"));
    mark_done_is_refused(&w, "a", A_IS_STOPPED).await;
}

#[tokio::test]
async fn an_interrupted_node_of_a_cancelled_run_is_not_marked_done() {
    let w = started(JOIN).await;
    interrupt(&w, "a").await;
    cancel(&w).await;
    assert_eq!(status(&w, "a"), Some(NodeStatus::Interrupted));
    mark_done_is_refused(&w, "a", A_IS_INTERRUPTED).await;
}

#[tokio::test]
async fn a_node_interrupted_before_it_started_was_never_started() {
    let w = world();
    seed_frozen(&w, "r1", JOIN).await;
    interrupt(&w, "a").await;
    cancel(&w).await;
    assert_eq!(status(&w, "a"), Some(NodeStatus::Interrupted));
    mark_done_is_refused(&w, "a", &never_started("a")).await;
}

#[tokio::test]
async fn a_stopped_node_is_still_skipped_once_its_run_is_parked() {
    let w = started(JOIN).await;
    stop(&w, "a").await;
    complete(&w, "b", 1, "b\n").await;
    reconcile_run_level_stall(&w.runs, "r1", StallPass::Live).await;
    let parked = state(&w, "r1");
    assert_eq!(parked.awaiting_reason_code.as_deref(), Some("run_stalled"));

    skip(&w, "a", 1).await;
    assert_eq!(status(&w, "a"), Some(NodeStatus::Skipped));
    assert_eq!(status(&w, "c"), Some(NodeStatus::Running));
}

#[tokio::test]
async fn an_interrupted_node_is_skipped_while_another_works() {
    let w = started(JOIN).await;
    interrupt(&w, "a").await;
    assert_eq!(state(&w, "r1").status, RunStatus::AwaitingUser);

    skip(&w, "a", 1).await;
    assert_eq!(status(&w, "a"), Some(NodeStatus::Skipped));
    assert_eq!(status(&w, "b"), Some(NodeStatus::Running));
    assert_eq!(state(&w, "r1").status, RunStatus::Running);
}

#[tokio::test]
async fn two_interrupted_nodes_are_skipped_one_after_the_other() {
    let w = started(JOIN).await;
    interrupt(&w, "a").await;
    interrupt(&w, "b").await;

    skip(&w, "a", 1).await;
    assert_eq!(status(&w, "a"), Some(NodeStatus::Skipped));
    assert_eq!(status(&w, "b"), Some(NodeStatus::Interrupted));
    assert_eq!(state(&w, "r1").status, RunStatus::AwaitingUser);
    assert_eq!(status(&w, "c"), None);

    skip(&w, "b", 1).await;
    assert_eq!(status(&w, "c"), Some(NodeStatus::Running));
    assert_eq!(state(&w, "r1").status, RunStatus::Running);
}

#[tokio::test]
async fn a_stopped_lap_of_a_fan_out_is_skipped_and_its_barrier_fires() {
    let w = started(FAN_OUT).await;
    complete(&w, "gen", 1, "---\ntopics: [x, y]\n---\n").await;
    stop(&w, "item").await;
    complete(&w, "item", 1, "x\n").await;
    let laps = |w: &World| {
        let run = state(w, "r1");
        let laps = run.nodes["item"].iterations.iter();
        laps.map(|it| (it.iter, it.status.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        laps(&w),
        [(1, NodeStatus::Completed), (2, NodeStatus::Stopped)]
    );
    assert_eq!(status(&w, "last"), None);

    skip(&w, "item", 2).await;
    assert_eq!(
        laps(&w),
        [(1, NodeStatus::Completed), (2, NodeStatus::Skipped)]
    );
    assert_eq!(status(&w, "last"), Some(NodeStatus::Running));
}

#[tokio::test]
async fn a_node_skipped_at_work_keeps_no_session_and_the_others_keep_theirs() {
    let w = started(JOIN).await;
    assert!(alive(&w, "a", 1) && alive(&w, "b", 1));

    skip(&w, "a", 1).await;
    assert_eq!(status(&w, "a"), Some(NodeStatus::Completed));
    assert!(!alive(&w, "a", 1), "the skipped node's agent works on");
    assert!(alive(&w, "b", 1), "b still works");
}

#[tokio::test]
async fn a_node_skipped_while_it_waits_for_a_person_keeps_no_session() {
    let w = started(JOIN).await;
    let waits = event("r1", EventKind::NodeAwaitingUser, Some("a"));
    w.runs.append_event().execute(&waits).await.unwrap();

    skip(&w, "a", 1).await;
    assert!(!alive(&w, "a", 1));
}

#[tokio::test]
async fn a_skipped_lap_of_a_fan_out_ends_its_own_session_only() {
    let w = started(FAN_OUT).await;
    complete(&w, "gen", 1, "---\ntopics: [x, y]\n---\n").await;
    assert!(alive(&w, "item", 1) && alive(&w, "item", 2));

    skip(&w, "item", 1).await;
    assert!(!alive(&w, "item", 1));
    assert!(alive(&w, "item", 2), "the other lap still works");
}

/// `command` on `worker`, at work, its request abandoned while the Run goes
/// on: `second` is being started, `worker`'s agent already ended. `second`
/// gets its session all the same, in the name of who made the gesture.
async fn abandoned_while_the_run_goes_on(command: &'static str) {
    let w = world();
    seed_relay(&w, "r1").await;
    advance_run(&w.runs, "r1").await;
    assert!(alive(&w, "worker", 1));
    write_out(&w, "r1", "worker");

    let started = Arc::new(Pause {
        kind: EventKind::NodeStarted,
        reached: Default::default(),
        go: Default::default(),
    });
    *w.store.pause.lock().unwrap() = Some(started.clone());
    let alice = Actor::Identified {
        namespace: "test".into(),
        id: "alice".into(),
    };
    let (runs, who) = (w.runs.clone(), alice.clone());
    let request = tokio::spawn(async move {
        let json = serde_json::json!({ "kind": command, "node_id": "worker", "iter": 1 });
        let request: RunCommandRequest = serde_json::from_value(json).unwrap();
        runs.run_command(&who, "r1".into(), request).await.status()
    });
    tokio::time::timeout(Duration::from_secs(10), started.reached.notified())
        .await
        .expect("second never started");
    assert!(
        !alive(&w, "worker", 1),
        "worker's agent ends before second starts"
    );

    request.abort();
    assert!(request.await.unwrap_err().is_cancelled());
    started.go.notify_one();
    settle().await;
    assert!(alive(&w, "second", 1), "second started without a session");
    let events = w.store.events.lock().unwrap();
    let second = events
        .iter()
        .find(|e| e.kind == EventKind::NodeStarted && e.node_id.as_deref() == Some("second"));
    assert_eq!(second.and_then(|e| e.actor()), Some(alice));
}

#[tokio::test]
async fn a_skip_whose_request_is_abandoned_still_starts_the_next_node() {
    abandoned_while_the_run_goes_on("skip_node").await;
}

#[tokio::test]
async fn a_mark_done_whose_request_is_abandoned_still_starts_the_next_node() {
    abandoned_while_the_run_goes_on("mark_node_done").await;
}
