//! What the creation of a Run on a provided Runner can rely on: a link whose
//! `send` wakes a tokio task, a provider told when its Affectation is
//! forgotten, a relaunch that names the commit to start from.

use super::fake::*;
use crate::application::Runner;
use crate::domain::contract::{RunnerEvent, RunnerRequest};
use pdo_extension_api::{AssignmentRequest, RunnerId};

/// Called on the runtime's only worker, as the creation of a Run once
/// called the Runner: the link's writer task gets the frames all the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_link_whose_send_wakes_a_tokio_task_is_answered_from_a_worker() {
    let w = world();
    *w.end.through_tokio.lock().unwrap() = true;
    let run = "20261201-000001-abc0001";
    assigned(&w, run);
    let wt = w.repo.path().join(format!(".pdo/runs/{run}/worktree"));
    let registry = w.registry.clone();
    let launched =
        tokio::spawn(async move { registry.launch_node(&command(run, wt, String::new())) })
            .await
            .unwrap()
            .expect("the Runner answered");
    assert!(matches!(launched.event, RunnerEvent::NodeLaunched { .. }));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_affectation_is_told_to_its_provider_once() {
    let w = world();
    let run = "20261201-000002-abc0002";
    let affectation = w
        .registry
        .assign(&AssignmentRequest::new(run), w.repo.path());
    assert_eq!(affectation.runner(), Some(RunnerId::new("r1")));

    w.registry.forget(run);
    assert_eq!(w.registry.runner_of(run), None);
    assert!(w.registry.provided_for(run).is_none());
    assert_eq!(*w.end.forgotten.lock().unwrap(), vec![run.to_string()]);

    // Nothing more to forget, and a Run on the embedded Runner tells no one.
    w.registry.forget(run);
    *w.end.assign_to.lock().unwrap() = None;
    let embedded = "20261201-000003-abc0003";
    w.registry
        .assign(&AssignmentRequest::new(embedded), w.repo.path());
    w.registry.forget(embedded);
    assert_eq!(w.end.forgotten.lock().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_named_for_a_sandboxed_run_is_forgotten_at_once() {
    let w = world();
    let run = "20261201-000005-abc0005";
    let affectation = w
        .registry
        .assign(&AssignmentRequest::new(run).sandboxed(true), w.repo.path());
    assert_eq!(affectation.runner(), None);
    assert_eq!(*w.end.forgotten.lock().unwrap(), vec![run.to_string()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_taking_a_run_over_is_told_the_commit_the_mirror_was_reset_to() {
    let w = world();
    let run = "20261201-000004-abc0004";
    let mirror = w.repo.path().join(format!(".pdo/runs/{run}/worktree"));
    std::fs::create_dir_all(&mirror).unwrap();
    git(&mirror, &["init", "-q"]);
    git(
        &mirror,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "pushed",
        ],
    );
    let head = String::from_utf8(
        std::process::Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&mirror)
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_string();
    let provided = w.registry.fresh(&RunnerId::new("r1")).unwrap();
    let root = w.repo.path().to_path_buf();
    tokio::task::spawn_blocking(move || provided.take_over(run, &root, &[], false))
        .await
        .unwrap()
        .unwrap();
    let prepared = w
        .end
        .requests
        .lock()
        .unwrap()
        .iter()
        .find_map(|r| match r {
            RunnerRequest::PrepareRun(p) => Some(p.clone()),
            _ => None,
        })
        .expect("the Run was prepared on the Runner");
    assert_eq!(prepared.reset_to.as_deref(), Some(head.as_str()));
}
