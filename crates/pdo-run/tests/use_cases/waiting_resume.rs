//! A command that brings a Run back asks a session slot again for its waiting
//! nodes: the sweep passed over them while the Run was stopped (CORE-685).
//!
//! The slot is held by the Run `held`, whose node is recorded on the log: it
//! frees without any sweep, as when the sweep came while `r1` was stopped.

use pdo_kernel::Actor;
use pdo_run::application::ports::InstanceDefaults;
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::application::scheduler::node_completion::retry_waiting_nodes;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::end_race::{cancel_abandoned_after, cancel_run, command, pause_run, A_THEN_B};
use crate::fakes::*;
use crate::halt_at_end::{complete, GATE_BESIDE_A_NODE};

/// `x` and `y` side by side, both fed by `Start`.
const PAIR: &str = r#"name: pair
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: x, name: X, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: y, name: Y, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: x, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: y, port: task } }
  - { source: { node: x, port: out }, target: { node: end, port: result } }
  - { source: { node: y, port: out }, target: { node: end, port: result } }
"#;

fn resume_run() -> serde_json::Value {
    serde_json::json!({ "kind": "resume_run" })
}

fn reopen_run() -> serde_json::Value {
    serde_json::json!({ "kind": "reopen_run" })
}

pub fn cap(w: &World, session_cap: i64) {
    *w.settings.defaults.lock().unwrap() = Some(InstanceDefaults {
        session_cap: Some(session_cap),
        ..InstanceDefaults::default()
    });
}

async fn record(w: &World, run_id: &str, kind: EventKind, node: &str) {
    let recorded = event(run_id, kind, Some(node));
    w.runs.append_event().execute(&recorded).await.unwrap();
}

pub async fn take_the_slot(w: &World) {
    seed_relay(w, "held").await;
    record(w, "held", EventKind::NodeStarted, "worker").await;
}

pub async fn free_the_slot(w: &World) {
    record(w, "held", EventKind::NodeCompleted, "worker").await;
}

/// `r1` of `yaml`, advanced once while `held` holds the only slot.
async fn waiting(yaml: &str) -> World {
    let w = world();
    cap(&w, 1);
    take_the_slot(&w).await;
    seed_frozen(&w, "r1", yaml).await;
    advance_run(&w.runs, "r1").await;
    w
}

/// How many events `kind` the log of `r1` holds for `node`.
fn count(w: &World, kind: EventKind, node: &str) -> usize {
    let events = w.store.events.lock().unwrap();
    events
        .iter()
        .filter(|e| e.run_id == "r1" && e.kind == kind && e.node_id.as_deref() == Some(node))
        .count()
}

fn status(w: &World, node: &str) -> NodeStatus {
    state(w, "r1").nodes[node].status.clone()
}

fn spawned(node: &str) -> serde_json::Value {
    serde_json::json!({
        "ok": true, "run_status": "running", "spawned": [{ "node_id": node, "iter": 1 }]
    })
}

/// The Run goes on again, nothing started: the answer says once that `node` waits
/// for the cap, and is no `noop`.
fn assert_throttled_once(answer: &serde_json::Value, node: &str) {
    assert_eq!(answer["run_status"], "running", "{answer}");
    assert_eq!(answer.get("noop"), None, "{answer}");
    let throttled = format!("node '{node}' iter 1 throttled into waiting (session cap)");
    let reason = answer["reason"].as_str().unwrap();
    assert_eq!(reason.matches(&throttled).count(), 1, "{answer}");
}

#[tokio::test]
async fn at_a_full_cap_the_command_says_the_node_waits_and_it_starts_once_a_slot_frees() {
    let w = waiting(A_THEN_B).await;
    assert_eq!(count(&w, EventKind::NodeWaiting, "a"), 1);

    command(&w, pause_run()).await;
    assert_throttled_once(&command(&w, resume_run()).await, "a");
    assert_eq!(count(&w, EventKind::NodeWaiting, "a"), 2);

    command(&w, cancel_run()).await;
    assert_throttled_once(&command(&w, reopen_run()).await, "a");
    assert_eq!(count(&w, EventKind::NodeWaiting, "a"), 3);

    free_the_slot(&w).await;
    retry_waiting_nodes(&w.runs).await;
    assert_eq!(status(&w, "a"), NodeStatus::Running);
}

#[tokio::test]
async fn a_waiting_node_after_a_completed_one_starts_once_and_the_completed_one_does_not() {
    let w = world();
    cap(&w, 2);
    take_the_slot(&w).await;
    seed_frozen(&w, "r1", A_THEN_B).await;
    advance_run(&w.runs, "r1").await;
    cap(&w, 1);
    complete(&w, "a", "done\n").await;
    settle().await;
    assert_eq!(status(&w, "b"), NodeStatus::Waiting);

    command(&w, pause_run()).await;
    free_the_slot(&w).await;
    assert_eq!(command(&w, resume_run()).await, spawned("b"));

    assert_eq!(count(&w, EventKind::NodeStarted, "a"), 1);
    assert_eq!(count(&w, EventKind::NodeStarted, "b"), 1);
}

#[tokio::test]
async fn of_two_waiting_nodes_one_slot_starts_one() {
    let w = waiting(PAIR).await;
    command(&w, pause_run()).await;
    free_the_slot(&w).await;

    assert_eq!(command(&w, resume_run()).await, spawned("x"));

    assert_eq!(status(&w, "x"), NodeStatus::Running);
    assert_eq!(status(&w, "y"), NodeStatus::Waiting);
    assert_eq!(count(&w, EventKind::NodeStarted, "y"), 0);
    assert_eq!(
        w.tmux.live.lock().unwrap().len(),
        1,
        "one slot, one session"
    );
}

/// `gate` ends the Run again as soon as its edges are read: what waits is asked
/// after them, and is not started in a Run that ends.
#[tokio::test]
async fn a_reopen_that_halts_the_run_again_does_not_start_the_waiting_node() {
    let w = world();
    cap(&w, 1);
    seed_frozen(&w, "r1", GATE_BESIDE_A_NODE).await;
    advance_run(&w.runs, "r1").await;
    assert_eq!(status(&w, "slow"), NodeStatus::Waiting);
    complete(&w, "gate", "done\n").await;
    settle().await;
    assert_eq!(state(&w, "r1").status, RunStatus::Halted);

    let answer = command(&w, reopen_run()).await;

    assert_eq!(answer["reason"], "run halted: gate says stop", "{answer}");
    assert_eq!(state(&w, "r1").status, RunStatus::Halted);
    assert_eq!(count(&w, EventKind::NodeStarted, "slow"), 0);
}

/// The Reopen launches the dead node itself: throttled there, it is not asked
/// a second time as a waiting node.
#[tokio::test]
async fn a_dead_node_reopened_at_a_full_cap_is_throttled_once() {
    let w = world();
    cap(&w, 1);
    seed_frozen(&w, "r1", A_THEN_B).await;
    record(&w, "r1", EventKind::NodeStarted, "a").await;
    let mut died = event("r1", EventKind::NodeInterrupted, Some("a"));
    died.payload = Some(serde_json::json!({
        "reason": "session_died: gone", "reason_code": "session_died",
    }));
    w.runs.append_event().execute(&died).await.unwrap();
    take_the_slot(&w).await;

    assert_throttled_once(&command(&w, reopen_run()).await, "a");
    assert_eq!(count(&w, EventKind::NodeWaiting, "a"), 1);
}

/// Every command that brings a Run back does the same, not Resume and Reopen
/// alone.
#[tokio::test]
async fn an_injected_artifact_that_reopens_the_run_starts_its_waiting_node() {
    let w = waiting(A_THEN_B).await;
    command(&w, cancel_run()).await;
    free_the_slot(&w).await;

    let inject = serde_json::json!({
        "kind": "inject_artifact", "path": "notes/hint.md", "content": "a hint\n",
    });
    command(&w, inject).await;

    assert_eq!(status(&w, "a"), NodeStatus::Running);
    assert_eq!(count(&w, EventKind::NodeStarted, "a"), 1);
}

/// The slot a cancelled Run frees goes to another Run's waiting node, even when
/// nobody is left to read the answer of the cancel.
#[tokio::test]
async fn a_cancel_whose_request_is_abandoned_still_starts_the_waiting_node_of_another_run() {
    let w = world();
    cap(&w, 1);
    seed_frozen(&w, "r1", A_THEN_B).await;
    advance_run(&w.runs, "r1").await;
    assert_eq!(status(&w, "a"), NodeStatus::Running);
    seed_relay(&w, "other").await;
    advance_run(&w.runs, "other").await;
    let worker = |w: &World| state(w, "other").nodes["worker"].status.clone();
    assert_eq!(worker(&w), NodeStatus::Waiting);

    cancel_abandoned_after(&w, &Actor::LocalOperator, EventKind::RunHalted).await;

    assert_eq!(state(&w, "r1").status, RunStatus::Halted);
    assert_eq!(worker(&w), NodeStatus::Running);
}
