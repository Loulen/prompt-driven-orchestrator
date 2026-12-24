//! The Secrets confiés of a Run on a provided Runner (revision 11): sent as
//! they are given, sent again to a Runner that takes the Run, kept on the
//! daemon's machine until the Run ends.

use std::sync::Arc;

use super::fake::*;
use crate::application::secrets::Secrets;
use crate::application::workspaces::Workspaces;
use crate::application::{Runner, RunnerRegistry};
use crate::domain::contract::{
    NodeCommand, Reply, RunnerRequest, SecretOp, SecretValue, PRIVATE_DIR_REVISION,
};

/// What the fake Runner answers a gesture on the secrets of a Run.
pub(super) fn answer(end: &FakeEnd, op: &SecretOp) -> Reply {
    match op {
        _ if *end.refuse_secrets.lock().unwrap() => Reply::err("disk full"),
        SecretOp::Names => Reply::ok(vec!["DEMO"]),
        SecretOp::Put { .. } => Reply::ok(()),
    }
}

/// The registry, off the loop: a request blocks.
async fn off<T: Send + 'static>(
    w: &World,
    ask: impl FnOnce(&Arc<RunnerRegistry>) -> T + Send + 'static,
) -> T {
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || ask(&registry))
        .await
        .unwrap()
}

/// A world whose Runner speaks this build's revision and holds `run`.
fn holding(run: &str) -> World {
    let w = world();
    *w.end.revision.lock().unwrap() = PRIVATE_DIR_REVISION;
    assigned(&w, run);
    w
}

async fn put(w: &World, run: &'static str, value: &'static str) -> Result<(), String> {
    off(w, move |r| {
        r.put_secret(run, "DEMO", &SecretValue::new(value))
            .map_err(|e| format!("{e:#}"))
    })
    .await
}

/// The values the Runner received, in order.
fn received(w: &World) -> Vec<String> {
    let requests = w.end.requests.lock().unwrap();
    let values = requests.iter().filter_map(|r| match r {
        RunnerRequest::Secrets {
            op: SecretOp::Put { name, value },
            ..
        } => {
            assert_eq!(name, "DEMO");
            Some(String::from_utf8(value.expose().to_vec()).unwrap())
        }
        _ => None,
    });
    values.collect()
}

fn node(w: &World, run: &str) -> NodeCommand {
    let worktree = w.repo.path().join(format!(".pdo/runs/{run}/worktree"));
    command(run, worktree, "go".into())
}

async fn launch(w: &World, run: &str) -> Result<(), String> {
    let command = node(w, run);
    off(w, move |r| {
        r.launch_node(&command)
            .map(|_| ())
            .map_err(|e| format!("{e:#}"))
    })
    .await
}

async fn forget(w: &World, run: &'static str) {
    off(w, move |r| r.remove_private_dir(run)).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_secret_reaches_the_runner_as_it_is_given_and_a_copy_stays() {
    const RUN: &str = "20261224-000002-sec0001";
    let w = holding(RUN);
    put(&w, RUN, "blue-horse").await.unwrap();

    assert_eq!(received(&w), ["blue-horse"]);
    let names = off(&w, |r| r.secret_names(RUN)).await.unwrap();
    assert_eq!(names, ["DEMO"], "as the Runner says");
    let kept = off(&w, |r| r.secrets_kept(RUN)).await.unwrap();
    assert_eq!(kept.len(), 1);

    // The Run ended: the daemon's copy goes, the rest is the Runner's.
    off(&w, |r| r.remove_secrets(RUN)).await.unwrap();
    assert!(off(&w, |r| r.secrets_kept(RUN)).await.unwrap().is_empty());
    forget(&w, RUN).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_that_takes_the_run_gets_its_secrets_before_the_first_session_only() {
    const RUN: &str = "20261224-000002-sec0002";
    let w = holding(RUN);
    let local = w.wiring.local.clone();
    tokio::task::spawn_blocking(move || {
        local.put_secret(RUN, "DEMO", &SecretValue::new("blue-horse"))
    })
    .await
    .unwrap()
    .unwrap();

    launch(&w, RUN).await.unwrap();
    assert_eq!(received(&w), ["blue-horse"]);
    let requests = w.end.requests.lock().unwrap().clone();
    let at = |wanted: fn(&RunnerRequest) -> bool| requests.iter().position(wanted).unwrap();
    assert!(
        at(|r| matches!(r, RunnerRequest::Secrets { .. }))
            < at(|r| matches!(r, RunnerRequest::LaunchNode(_)))
    );

    launch(&w, RUN).await.unwrap();
    assert_eq!(received(&w).len(), 1, "it has them");
    forget(&w, RUN).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_secret_the_runner_did_not_take_is_said_and_goes_with_the_next_launch() {
    const RUN: &str = "20261224-000002-sec0003";
    let w = holding(RUN);
    launch(&w, RUN).await.unwrap();
    *w.end.refuse_secrets.lock().unwrap() = true;

    let refused = put(&w, RUN, "blue-horse").await.unwrap_err();
    assert!(refused.contains("disk full"), "{refused}");
    assert!(!refused.contains("blue"), "{refused}");
    // No session starts without what it was given.
    let refused = launch(&w, RUN).await.unwrap_err();
    assert!(refused.contains("DEMO"), "{refused}");
    assert!(!refused.contains("blue"), "{refused}");

    *w.end.refuse_secrets.lock().unwrap() = false;
    let before = received(&w).len();
    launch(&w, RUN).await.unwrap();
    assert_eq!(received(&w).len(), before + 1);
    forget(&w, RUN).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_too_old_to_keep_a_secret_is_sent_none() {
    const RUN: &str = "20261224-000002-sec0004";
    let w = holding(RUN);
    *w.end.revision.lock().unwrap() = PRIVATE_DIR_REVISION - 1;

    let refused = put(&w, RUN, "blue-horse").await.unwrap_err();

    assert!(refused.contains("update its pdo"), "{refused}");
    assert!(received(&w).is_empty());
    forget(&w, RUN).await;
}
