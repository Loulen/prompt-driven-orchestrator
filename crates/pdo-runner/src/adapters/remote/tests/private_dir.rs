//! The Dossier privé of a Run on a provided Runner (revision 11): marked in
//! the environment sent, never resolved by the daemon; a Runner that would
//! hand the mark over as it is gets no launch that names it.

use super::fake::*;
use crate::application::Runner;
use crate::domain::contract::private_dir::RUN_PRIVATE_DIR;
use crate::domain::contract::{NodeCommand, RunnerRequest, PRIVATE_DIR_REVISION};

const RUN: &str = "20261224-000001-abc0001";

/// A launch on a Runner of `revision`, `value` in one of its variables: its
/// outcome, and the variable as the Runner received it.
async fn launched(revision: u32, value: &str) -> (Result<(), String>, Option<String>) {
    let w = world();
    *w.end.revision.lock().unwrap() = revision;
    assigned(&w, RUN);
    let worktree = w.repo.path().join(format!(".pdo/runs/{RUN}/worktree"));
    let command = NodeCommand {
        session_env: vec![("TOOL_CONFIG".into(), value.into())],
        ..command(RUN, worktree, "go".into())
    };
    let registry = w.registry.clone();
    let outcome = tokio::task::spawn_blocking(move || registry.launch_node(&command))
        .await
        .unwrap();
    let received = w.end.requests.lock().unwrap().iter().find_map(|r| match r {
        RunnerRequest::LaunchNode(c) => Some(c.session_env[0].1.clone()),
        _ => None,
    });
    (outcome.map(|_| ()).map_err(|e| e.to_string()), received)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_runner_receives_the_mark_and_chooses_the_path() {
    let marked = format!("{RUN_PRIVATE_DIR}/config");
    let (outcome, received) = launched(PRIVATE_DIR_REVISION, &marked).await;
    assert_eq!(outcome, Ok(()));
    assert_eq!(received, Some(marked));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_too_old_is_refused_a_launch_that_names_the_folder_and_no_other() {
    let (outcome, received) = launched(PRIVATE_DIR_REVISION - 1, RUN_PRIVATE_DIR).await;
    let why = outcome.unwrap_err();
    assert!(why.contains("TOOL_CONFIG"), "{why}");
    assert!(why.contains("update its pdo"), "{why}");
    assert_eq!(received, None, "nothing it cannot read is sent");

    let (outcome, received) = launched(PRIVATE_DIR_REVISION - 1, "plain").await;
    assert_eq!((outcome, received), (Ok(()), Some("plain".into())));
}
