//! A node whose session could not be opened says why, down to the first cause.

use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::RunStatus;

use crate::fakes::*;

#[tokio::test]
async fn a_failed_launch_says_its_whole_cause() {
    let w = world();
    seed_relay(&w, "r1").await;
    *w.tmux.refusal.lock().unwrap() = Some(("seed batch 1/1", "no space left on device"));

    advance_run(&w.runs, "r1").await;

    let events = w.store.events.lock().unwrap().clone();
    let interrupted = events
        .iter()
        .find(|e| e.kind == EventKind::NodeInterrupted)
        .expect("the interruption");
    let payload = interrupted.payload.as_ref().unwrap();
    let reason = payload["reason"].as_str().unwrap();
    assert!(
        reason.ends_with("for node worker: seed batch 1/1: no space left on device"),
        "{reason}"
    );
    assert_eq!(payload["reason_code"], "spawn_aborted");
    assert_eq!(state(&w, "r1").status, RunStatus::AwaitingUser);
}
