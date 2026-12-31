//! The watch of the harness dialogs (CORE-400) against a turn end written while
//! it decides on the log it read (CORE-745): the turn end stays, whatever the
//! watch was about to write.

use pdo_run::application::harness_dialog::watch_dialogs;
use pdo_run::domain::event::{Event, EventKind};
use pdo_runner::AttemptKey;
use pdo_session::domain::names::node_session_name;
use serde_json::json;

use crate::fakes::*;

const DIALOG: &str =
    include_str!("../../../pdo-harness/tests/fixtures/dialogs/claude-2.1.358-trust-repository.txt");

/// `r1`, its `worker` just launched, its terminal showing the harness's dialog.
async fn asked() -> World {
    let w = world();
    seed_relay(&w, "r1").await;
    let started = event("r1", EventKind::NodeStarted, Some("worker"));
    w.runs.append_event().execute(&started).await.unwrap();
    let session = node_session_name("r1", "worker", 1);
    w.tmux.live.lock().unwrap().insert(session.clone());
    let key = AttemptKey::new("r1", "worker", 1, 1);
    w.runs.dialog_watch().watch(key, &session, "claude");
    shows(&w, DIALOG);
    w
}

fn shows(w: &World, pane: &str) {
    let session = node_session_name("r1", "worker", 1);
    w.tmux.panes.lock().unwrap().insert(session, pane.into());
}

/// The turn end of `worker`, written right after the next read of the log.
fn its_turn_ends_meanwhile(w: &World) {
    let written = w.store.events.lock().unwrap().len() as i64;
    *w.store.overtaken_by.lock().unwrap() = vec![Event {
        id: Some(written + 1),
        payload: Some(json!({ "cause": "turn_ended" })),
        ..event("r1", EventKind::NodeAwaitingUser, Some("worker"))
    }];
}

/// The cause of the wait of `worker`, `None` when it waits on nothing.
fn waits_on(w: &World) -> Option<String> {
    let run = state(w, "r1");
    let awaiting = run.nodes["worker"].awaiting.as_ref();
    awaiting.map(|wait| wait.cause.clone())
}

#[tokio::test]
async fn a_dialog_on_the_screen_is_a_wait_lifted_once_it_left() {
    let w = asked().await;
    watch_dialogs(&w.runs).await;
    assert_eq!(waits_on(&w).as_deref(), Some("harness_dialog"));
    shows(&w, "working");
    watch_dialogs(&w.runs).await;
    assert_eq!(waits_on(&w), None);
    assert_eq!(
        kinds(&w, "r1").last(),
        Some(&EventKind::NodeResumed),
        "the wait is lifted"
    );
}

#[tokio::test]
async fn a_turn_end_written_while_the_answered_dialog_is_lifted_stays() {
    let w = asked().await;
    watch_dialogs(&w.runs).await;
    shows(&w, "done");
    its_turn_ends_meanwhile(&w);
    for pass in 1..=3 {
        watch_dialogs(&w.runs).await;
        assert_eq!(waits_on(&w).as_deref(), Some("turn_ended"), "pass {pass}");
    }
    assert!(!kinds(&w, "r1").contains(&EventKind::NodeResumed));
}

#[tokio::test]
async fn a_turn_end_written_while_a_dialog_is_declared_stays() {
    let w = asked().await;
    its_turn_ends_meanwhile(&w);
    watch_dialogs(&w.runs).await;
    assert_eq!(waits_on(&w).as_deref(), Some("turn_ended"));
    shows(&w, "done");
    watch_dialogs(&w.runs).await;
    assert_eq!(waits_on(&w).as_deref(), Some("turn_ended"));
}
