//! A Run with nothing at work and nothing to start never stays `running`
//! (CORE-645): past its end, it ends, at once at the start of the daemon; else
//! it waits for its user and says why.

use std::sync::Arc;

use pdo_run::application::boot_recovery::run_boot_recovery;
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::application::scheduler::stall::{reconcile_run_level_stall, StallPass};
use pdo_run::domain::event::EventKind;
use pdo_run::domain::run_stall::SPAWN_STALL_GRACE_SECS;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::fakes::*;
use crate::on_demand::{complete, status_of};

/// `start -> a -> end`, `into_end` added to the edge into `End`.
fn single(into_end: &str) -> String {
    format!(
        r#"name: single
version: "1.0"
nodes:
  - {{ id: start, name: Start, type: start, outputs: [{{ name: user_prompt }}] }}
  - {{ id: a, name: A, type: agent, isolated_worktree: false, outputs: [{{ name: out }}] }}
  - {{ id: end, name: End, type: end, inputs: [{{ name: result }}] }}
edges:
  - {{ source: {{ node: start, port: user_prompt }}, target: {{ node: a, port: task }} }}
  - {{ source: {{ node: a, port: out }}, target: {{ node: end, port: result }}{into_end} }}
"#
    )
}

/// The Run `r1` of `yaml` whose daemon died after `node` completed: what its
/// completion wrote next is not in the log.
async fn cut_after(w: &World, yaml: &str, node: &str) {
    seed_frozen(w, "r1", yaml).await;
    advance_run(&w.runs, "r1").await;
    complete(w, "r1", node, 1).await;
    let mut events = w.store.events.lock().unwrap();
    let completed = events
        .iter()
        .position(|e| e.kind == EventKind::NodeCompleted && e.node_id.as_deref() == Some(node));
    events.truncate(completed.unwrap() + 1);
}

fn count(w: &World, kind: EventKind) -> usize {
    kinds(w, "r1").iter().filter(|k| **k == kind).count()
}

async fn sweep(w: &World) {
    reconcile_run_level_stall(&w.runs, "r1", StallPass::Live).await;
}

#[tokio::test]
async fn a_run_cut_before_its_end_is_ended_at_the_start_of_the_daemon() {
    let w = world();
    cut_after(&w, &single(""), "a").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Running);

    run_boot_recovery(&w.runs).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    run_boot_recovery(&w.runs).await;
    assert_eq!(count(&w, EventKind::RunCompleted), 1);
    assert_eq!(count(&w, EventKind::RunInterrupted), 0);
}

#[tokio::test]
async fn a_sweep_ends_a_run_past_its_end_once_the_grace_is_over() {
    let w = world();
    cut_after(&w, &single(""), "a").await;
    sweep(&w).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Running);

    age(&w, SPAWN_STALL_GRACE_SECS + 1);
    sweep(&w).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    assert_eq!(count(&w, EventKind::RunCompleted), 1);
}

#[tokio::test]
async fn a_run_cut_before_its_halt_is_halted_with_its_reason() {
    let w = world();
    cut_after(&w, &single(", reason: \"enough\""), "a").await;
    run_boot_recovery(&w.runs).await;
    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::Halted);
    assert_eq!(run.failure_reason.as_deref(), Some("enough"));
}

/// The end the log refuses is not a wait for the user: the next pass writes it.
#[tokio::test]
async fn an_end_that_could_not_be_written_is_tried_again() {
    let w = world();
    cut_after(&w, &single(""), "a").await;
    age(&w, SPAWN_STALL_GRACE_SECS + 1);
    *w.store.failing_summary.lock().unwrap() = true;
    sweep(&w).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Running);
    assert_eq!(count(&w, EventKind::RunInterrupted), 0);

    sweep(&w).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

#[tokio::test]
async fn a_run_cut_before_its_next_node_is_not_ended() {
    let w = world();
    cut_after(&w, RELAY, "worker").await;
    run_boot_recovery(&w.runs).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Running);
    assert_eq!(count(&w, EventKind::RunCompleted), 0);
}

#[tokio::test]
async fn a_paused_run_at_rest_is_left_alone() {
    let w = world();
    cut_after(&w, &single(""), "a").await;
    let paused = event("r1", EventKind::RunPaused, None);
    w.runs.append_event().execute(&paused).await.unwrap();
    age(&w, SPAWN_STALL_GRACE_SECS + 1);
    let before = kinds(&w, "r1");
    sweep(&w).await;
    run_boot_recovery(&w.runs).await;
    assert_eq!(kinds(&w, "r1"), before);
}

/// A failure is not buried under an end the Run had reached besides.
#[tokio::test]
async fn a_run_past_its_end_with_a_failed_node_waits_for_its_user() {
    let w = world();
    cut_after(&w, &single(""), "a").await;
    for kind in [EventKind::NodeStarted, EventKind::NodeFailed] {
        let of_side = event("r1", kind, Some("side"));
        w.runs.append_event().execute(&of_side).await.unwrap();
    }
    run_boot_recovery(&w.runs).await;
    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::AwaitingUser);
    let reason = run.awaiting_reason.unwrap();
    assert!(reason.ends_with("blocked behind: side"), "{reason}");
}

/// `start -> a -> rev -> end`, `rev` on demand: at rest once `a` is done.
const HELD: &str = r#"name: held
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: a, name: A, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: rev, name: Rev, type: agent, isolated_worktree: false, on_demand: true, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: a, port: task } }
  - { source: { node: a, port: out }, target: { node: rev, port: task } }
  - { source: { node: rev, port: out }, target: { node: end, port: result } }
"#;

/// The sweep read the Run at rest, then a ▶ launched a node before it could
/// write: the Run does not end up waiting for its user over a node at work.
#[tokio::test]
async fn a_node_launched_meanwhile_keeps_its_run_from_being_parked() {
    let w = world();
    cut_after(&w, HELD, "a").await;
    age(&w, SPAWN_STALL_GRACE_SECS + 1);

    let launching = w.runs.admission_lock().lock().await;
    let runs = Arc::clone(&w.runs);
    let swept = tokio::spawn(async move {
        reconcile_run_level_stall(&runs, "r1", StallPass::Live).await;
    });
    settle().await;
    assert!(!swept.is_finished(), "the park waits for the launch");
    let started = event("r1", EventKind::NodeStarted, Some("rev"));
    w.runs.append_event().execute(&started).await.unwrap();
    drop(launching);
    swept.await.unwrap();

    assert_eq!(status_of(&w, "r1", "rev"), Some(NodeStatus::Running));
    assert_eq!(state(&w, "r1").status, RunStatus::Running);
    assert_eq!(count(&w, EventKind::RunInterrupted), 0);
}

/// The tail of a completion can stay silent for longer than the grace (a slow
/// launch): the Run it is advancing is neither ended nor parked.
#[tokio::test]
async fn a_run_being_advanced_is_not_at_rest() {
    let w = world();
    cut_after(&w, HELD, "a").await;
    let resetting = w.runs.begin_reset("r1").await;
    age(&w, SPAWN_STALL_GRACE_SECS + 1);
    sweep(&w).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Running);

    drop(resetting);
    sweep(&w).await;
    assert_eq!(state(&w, "r1").status, RunStatus::AwaitingUser);
}
