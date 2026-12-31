//! Two starts of a Run's Pipeline Manager at once: « Start manager », the
//! sending of review comments, the creation of the Run. One of them starts it,
//! and each knows whether its message is in the launch prompt (CORE-703).

use std::path::PathBuf;
use std::sync::Arc;

use pdo_kernel::Actor;
use pdo_run::application::manager::{ensure_run_manager, spawn_manager_session};
use pdo_run::application::node::prompt::RunNameHint;
use pdo_runner::adapters::embedded::testing::FakeTmux;
use pdo_session::domain::names::{manager_session_name, prompt_file_name};
use pdo_workspace::adapters::git::worktrees::worktree_dir_for_run;
use pretty_assertions::assert_eq;

use crate::harness::event_log::{project, EventKind};
use crate::harness::*;
use crate::helpers::*;

const RUN: &str = "manager-start";
const MESSAGE: &str = "[rc-001] notes.txt R3: look here";

struct Started {
    state: Arc<TestState>,
    tmux: Arc<FakeTmux>,
    worktree: PathBuf,
}

impl Started {
    /// A Run at work, its worktree there, its manager not started.
    async fn new() -> Self {
        let tmux = Arc::new(FakeTmux::default());
        let state = test_state_with_tmux(Some(tmux.clone())).await;
        seed_run_for_node_control(&state, RUN, "p").await;
        let worktree = worktree_dir_for_run(&state.repo_root, RUN);
        std::fs::create_dir_all(&worktree).unwrap();
        Self {
            state,
            tmux,
            worktree,
        }
    }

    /// Whether this start, `message` in hand, started the manager.
    async fn ensure(&self, message: Option<&str>) -> bool {
        let events = load_events(&self.state.db, RUN).await.unwrap();
        let run = project(&events).unwrap();
        ensure_run_manager(&self.state.run, RUN, &run, &Actor::LocalOperator, message)
            .await
            .unwrap()
    }

    /// The start of the Run's creation, which hands no message.
    async fn at_creation(&self) -> bool {
        let hint = RunNameHint::UserProvided;
        spawn_manager_session(
            &self.state.run,
            RUN,
            &self.worktree,
            hint,
            false,
            None,
            None,
        )
        .await
    }

    /// The manager was started once, and its launch prompt holds [`MESSAGE`]
    /// if and only if the sending is told it started it: told otherwise, the
    /// sending types its message.
    async fn assert_one_start(&self, sending: bool, other: bool, case: &str) {
        assert!(sending != other, "{case}: one start, got {sending} {other}");
        let created = self.tmux.created.lock().unwrap().clone();
        assert_eq!(created, [manager_session_name(RUN)], "{case}");
        let file = prompt_file_name("__manager__", 0);
        let prompt = std::fs::read_to_string(self.worktree.join(".pdo/prompts").join(file));
        assert_eq!(prompt.unwrap().contains(MESSAGE), sending, "{case}");
        let events = load_events(&self.state.db, RUN).await.unwrap();
        let written = events
            .iter()
            .filter(|e| e.kind == EventKind::ManagerStarted);
        assert_eq!(written.count(), 1, "{case}: one start in the log");
    }
}

#[tokio::test]
async fn a_start_and_a_sending_at_once_start_one_manager_and_lose_no_message() {
    let run = Started::new().await;
    let (sending, start) = tokio::join!(run.ensure(Some(MESSAGE)), run.ensure(None));
    run.assert_one_start(sending, start, "sending first").await;

    let run = Started::new().await;
    let (start, sending) = tokio::join!(run.ensure(None), run.ensure(Some(MESSAGE)));
    run.assert_one_start(sending, start, "start first").await;
}

#[tokio::test]
async fn the_start_of_the_creation_and_a_sending_at_once_lose_no_message() {
    let run = Started::new().await;
    let (sending, creation) = tokio::join!(run.ensure(Some(MESSAGE)), run.at_creation());
    run.assert_one_start(sending, creation, "sending first")
        .await;

    let run = Started::new().await;
    let (creation, sending) = tokio::join!(run.at_creation(), run.ensure(Some(MESSAGE)));
    run.assert_one_start(sending, creation, "creation first")
        .await;
}

/// The manager came up between the check of a sending and its own launch.
#[tokio::test]
async fn a_sending_that_finds_the_manager_just_started_types_its_message() {
    let run = Started::new().await;
    let tmux = run.tmux.clone();
    let started = move || {
        let mut sessions = tmux.sessions.lock().unwrap();
        sessions.insert(manager_session_name(RUN));
    };
    *run.tmux.once_absent.lock().unwrap() = Some(Box::new(started));
    assert!(!run.ensure(Some(MESSAGE)).await, "another start won");
}
