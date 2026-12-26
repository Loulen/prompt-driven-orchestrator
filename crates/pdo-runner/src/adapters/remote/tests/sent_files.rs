//! Files the daemon wrote into a Run's worktree while its session runs, sent
//! to the provided Runner (CORE-715).

use std::path::PathBuf;
use std::time::Duration;

use super::super::RemoteTimeouts;
use super::fake::*;
use super::seed::{apply_seeds, put, worktree, RUN};
use crate::application::workspaces::Workspaces;
use crate::domain::contract::RunnerRequest;

const DIR: &str = ".pdo/artifacts/_attachments/n";

async fn send(w: &World, files: &[&str]) -> anyhow::Result<()> {
    let registry = w.registry.clone();
    let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
    tokio::task::spawn_blocking(move || registry.send_files(RUN, &files))
        .await
        .unwrap()
}

/// The paths of each `Seed` the fake Runner received.
fn seeds(w: &World) -> Vec<Vec<String>> {
    let requests = w.end.requests.lock().unwrap();
    requests
        .iter()
        .filter_map(|r| match r {
            RunnerRequest::Seed { files, .. } => {
                Some(files.iter().map(|f| f.path.clone()).collect())
            }
            _ => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_named_files_go_in_order_and_replace_the_runners_copy() {
    let w = world();
    assigned(&w, RUN);
    let runner = tempfile::tempdir().unwrap();
    let there = runner.path().join(".pdo/runs").join(RUN).join("worktree");
    let (a, b) = (format!("{DIR}/a.png"), format!("{DIR}/b.png"));
    put(&worktree(&w).join(&a), "new a");
    put(&worktree(&w).join(&b), "b");
    put(&worktree(&w).join(DIR).join("earlier.png"), "sent before");
    put(&there.join(&a), "left by a send given up on");

    send(&w, &[&b, &a]).await.unwrap();

    let in_run = |rel: &str| format!(".pdo/runs/{RUN}/worktree/{rel}");
    assert_eq!(seeds(&w), [[in_run(&b), in_run(&a)]]);
    apply_seeds(&w, runner.path(), 0);
    assert_eq!(std::fs::read_to_string(there.join(&a)).unwrap(), "new a");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_send_stops_at_the_first_batch_the_runner_does_not_take() {
    let w = world();
    assigned(&w, RUN);
    let files: Vec<String> = (0..3).map(|i| format!("{DIR}/{i}.bin")).collect();
    for file in &files {
        put(&worktree(&w).join(file), &"x".repeat(3 * 1024 * 1024));
    }
    *w.end.seeds_before_refusal.lock().unwrap() = Some(1);

    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let error = send(&w, &files).await.unwrap_err();

    assert_eq!(error.root_cause().to_string(), "disk full");
    assert_eq!(seeds(&w).len(), 2, "the third batch never left");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_silent_runner_is_waited_for_as_long_as_a_command_not_as_a_launch() {
    let w = world_timed(RemoteTimeouts {
        command: Duration::from_millis(300),
        ..RemoteTimeouts::default()
    });
    assigned(&w, RUN);
    let file = format!("{DIR}/a.png");
    put(&worktree(&w).join(&file), "a");
    send(&w, &[&file]).await.unwrap();
    *w.end.drops.lock().unwrap() = true;

    let waited = tokio::time::timeout(Duration::from_secs(30), send(&w, &[&file]))
        .await
        .expect("bounded by the command's timeout");
    let error = waited.unwrap_err().root_cause().to_string();
    assert!(error.contains("did not answer within"), "{error}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_on_the_embedded_runner_sends_nothing() {
    let w = world();
    // Not even read: the sessions work where the daemon wrote it.
    send(&w, &["not/there.png"]).await.unwrap();
    assert!(w.end.requests.lock().unwrap().is_empty());
}
