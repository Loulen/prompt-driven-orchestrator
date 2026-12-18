//! The state of a Run's clone on a provided Runner (revision 9), asked before
//! an archive deletes it: told by a Runner that speaks it, an error naming
//! why from one that cannot (below revision 9, unreachable), never clean.

use super::fake::*;
use crate::domain::contract::{CloneCommit, CloneState, RunnerRequest, CLONE_STATE_REVISION};

const RUN: &str = "20261217-000001-abc0001";

fn asked(w: &World) -> Vec<Vec<String>> {
    w.end
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter_map(|r| match r {
            RunnerRequest::CloneState { run_id, pushed } if run_id == RUN => Some(pushed.clone()),
            _ => None,
        })
        .collect()
}

async fn clone_state(w: &World) -> Option<(String, Result<CloneState, String>)> {
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || registry.clone_state(RUN, &["abc".to_string()]))
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_at_revision_8_tells_what_its_clone_holds() {
    let w = world();
    *w.end.revision.lock().unwrap() = CLONE_STATE_REVISION;
    let held = CloneState {
        files: vec!["worktree/notes.txt".into()],
        commits: vec![CloneCommit {
            sha: "def".into(),
            subject: "never pushed".into(),
        }],
        more_files: 0,
        unreadable: None,
    };
    *w.end.clone_state.lock().unwrap() = held.clone();
    assigned(&w, RUN);
    let (runner, state) = clone_state(&w).await.expect("on a provided Runner");
    assert_eq!(runner, "r1");
    assert_eq!(state, Ok(held));
    assert_eq!(asked(&w), vec![vec!["abc".to_string()]]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_below_revision_8_is_never_asked_and_cannot_tell() {
    let w = world();
    *w.end.revision.lock().unwrap() = CLONE_STATE_REVISION - 1;
    assigned(&w, RUN);
    let (_, state) = clone_state(&w).await.unwrap();
    let why = state.unwrap_err();
    assert!(why.contains("revision 8"), "{why}");
    assert!(asked(&w).is_empty(), "nothing it cannot read is sent");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreachable_runner_cannot_tell() {
    let w = world();
    *w.end.revision.lock().unwrap() = CLONE_STATE_REVISION;
    assigned(&w, RUN);
    *w.end.reachable.lock().unwrap() = false;
    let (_, state) = clone_state(&w).await.unwrap();
    assert!(state.unwrap_err().contains("cannot reach"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_on_the_embedded_runner_has_no_clone_to_ask() {
    let w = world();
    *w.end.assign_to.lock().unwrap() = None;
    assert!(clone_state(&w).await.is_none());
}
