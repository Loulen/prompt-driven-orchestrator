//! The *Ménage de fin de Run* (ADR-0136): a Runner stops what the daemon no
//! longer entrusts to it as a live Run.
//!
//! - a Run that ends on the provided Runner leaves no process detached in
//!   its workspace, and keeps its workspace;
//! - its archive stops everything left there and removes the workspace;
//! - a Run that ended while its Runner was down is tidied when the Runner
//!   links again, from its workspace on disk;
//! - a Run reopened runs again in the workspace it kept;
//! - the embedded Runner follows the same rule.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::provided_runner::{
    create_run, fixture, run_state, script, wait_for, wait_node, worktree, Fixture,
};
use crate::provided_runner_tentative::post;
use crate::test_extension::runners::{Answer, RUNNER};

/// A script that leaves a process named `tag` running detached in its
/// working directory (a server an agent started for its tests), then
/// writes its output. `stuck`: only its first run does it, and then waits
/// there on the provided Runner.
fn leaves_a_process(tag: &str, stuck: bool) -> String {
    let leave = format!("setsid bash -c 'exec -a {tag} sleep 600' </dev/null >/dev/null 2>&1 &\n");
    let body = if stuck {
        format!(
            "if mkdir \"$HOME/{tag}\" 2>/dev/null; then\n{leave}\
             case \"$(pwd)\" in *runner-root*) sleep 600;; esac\nfi\n"
        )
    } else {
        leave
    };
    format!(
        "#!/usr/bin/env bash\nset -euo pipefail\n{body}\
         echo 'a was here' > a.txt\n\
         printf 'output of a on %s\\n' \"$(pwd)\" > \"$PDO_OUTPUT_OUT\"\n"
    )
}

/// The pids of the processes whose name (`argv[0]`) is `tag`, and the
/// working directory of each.
fn processes_named(tag: &str) -> Vec<(u32, Option<PathBuf>)> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let pid: u32 = e.file_name().to_str()?.parse().ok()?;
            let cmdline = std::fs::read(e.path().join("cmdline")).ok()?;
            let argv0 = cmdline.split(|b| *b == 0).next()?;
            (argv0 == tag.as_bytes()).then(|| (pid, std::fs::read_link(e.path().join("cwd")).ok()))
        })
        .collect()
}

/// Until a process named `tag` runs.
async fn until_running(tag: &str) -> Vec<(u32, Option<PathBuf>)> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let found = processes_named(tag);
        if !found.is_empty() {
            return found;
        }
        assert!(Instant::now() < deadline, "{tag} never ran");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Until no process named `tag` runs.
async fn until_gone(tag: &str, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(40);
    while !processes_named(tag).is_empty() {
        assert!(
            Instant::now() < deadline,
            "{what}: {:?} still runs",
            processes_named(tag)
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Start a process named `tag` detached in `dir`, as an agent's.
fn detached_in(dir: &Path, tag: &str) {
    std::process::Command::new("bash")
        .args([
            "-c",
            &format!("setsid bash -c 'exec -a {tag} sleep 600' </dev/null >/dev/null 2>&1 &"),
        ])
        .current_dir(dir)
        .status()
        .unwrap();
}

async fn finished(f: &Fixture, run_id: &str) -> Value {
    wait_for(
        &f.daemon,
        run_id,
        "the Run to end",
        Duration::from_secs(90),
        |r| ["completed", "failed", "halted"].contains(&r["status"].as_str().unwrap_or("")),
    )
    .await
}

/// The root of the Run's clone on the provided Runner.
async fn workspace_of(f: &Fixture, run_id: &str) -> PathBuf {
    let run = run_state(&f.daemon, run_id).await;
    PathBuf::from(
        run["runner_workspace"]
            .as_str()
            .unwrap_or_else(|| panic!("cloned nowhere: {run:#}")),
    )
}

/// A command on `run_id`, the teardown it queued done.
async fn command(f: &Fixture, run_id: &str, body: Value) -> Value {
    let answer = post(f, &format!("/runs/{run_id}/commands"), body).await;
    f.daemon.teardowns_settled().await;
    answer
}

/// `base`, made unique to this test process: the gates of several Runs on one
/// host run these tests at once, and a process name shared between them lets
/// one gate wait on, or kill, the process of another.
fn unique(base: &str) -> String {
    format!("{base}-{}", std::process::id())
}

/// Kill whatever a failed test left.
struct Reaper<'a>(&'a str);

impl Drop for Reaper<'_> {
    fn drop(&mut self) {
        for (pid, _) in processes_named(self.0) {
            let _ = std::process::Command::new("kill")
                .args(["-KILL", &pid.to_string()])
                .status();
        }
    }
}

#[tokio::test]
async fn a_run_that_ends_on_a_provided_runner_leaves_nothing_running_and_its_archive_nothing_at_all(
) {
    let tag = &unique("pdo-eor-ended");
    let _reaper = Reaper(tag);
    let f = fixture([leaves_a_process(tag, false), script("b")], |_| {}).await;
    let run_id = create_run(&f.daemon).await;
    let run = finished(&f, &run_id).await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(run["runner"], RUNNER, "{run:#}");

    // Its process ran in the clone, and stops with the end of the Run.
    let workspace = workspace_of(&f, &run_id).await;
    until_gone(tag, "the end of the Run").await;
    assert!(workspace.is_dir(), "a Run ended keeps its workspace");

    // Archived: what still ran there stops, the workspace goes.
    let worktree = workspace.join(".pdo/runs").join(&run_id).join("worktree");
    let left = &unique("pdo-eor-archived");
    let _left = Reaper(left);
    detached_in(&worktree, left);
    until_running(left).await;
    // Forced: its nodes' commits are merged nowhere (a work not retained).
    command(&f, &run_id, json!({ "kind": "cleanup_run", "force": true })).await;
    until_gone(left, "the archive of the Run").await;
    let deadline = Instant::now() + Duration::from_secs(30);
    while workspace.exists() {
        assert!(Instant::now() < deadline, "the workspace stays");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test]
async fn a_run_that_ended_while_its_runner_was_down_is_tidied_when_it_links_again() {
    let tag = &unique("pdo-eor-restarted");
    let _reaper = Reaper(tag);
    let f = fixture([leaves_a_process(tag, true), script("b")], |_| {}).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "a", "running").await;
    let running = until_running(tag).await;
    let workspace = workspace_of(&f, &run_id).await;
    assert!(
        running
            .iter()
            .all(|(_, cwd)| cwd.as_ref().is_some_and(|c| c.starts_with(&workspace))),
        "{running:?} in {}",
        workspace.display()
    );

    // The Runner's process stops; the Run ends on the daemon meanwhile.
    f.control.runners.kill(RUNNER);
    wait_node(&f.daemon, &run_id, "a", "interrupted").await;
    command(&f, &run_id, json!({ "kind": "cancel_run" })).await;
    let run = finished(&f, &run_id).await;
    assert_eq!(run["status"], "halted", "{run:#}");
    assert!(
        !processes_named(tag).is_empty(),
        "nobody tidied it yet: the Runner is down"
    );

    // A Runner process starts again on the same root, linked by a new Run:
    // the Run that ended is tidied there, its workspace kept.
    let next = create_run(&f.daemon).await;
    until_gone(tag, "the Runner linking again").await;
    assert!(workspace.is_dir(), "a Run ended keeps its workspace");
    let run = finished(&f, &next).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
}

#[tokio::test]
async fn a_run_reopened_after_its_end_runs_again_in_the_workspace_it_kept() {
    let tag = &unique("pdo-eor-reopened");
    let _reaper = Reaper(tag);
    let f = fixture([leaves_a_process(tag, false), script("b")], |_| {}).await;
    let run_id = create_run(&f.daemon).await;
    assert_eq!(finished(&f, &run_id).await["status"], "completed");
    let workspace = workspace_of(&f, &run_id).await;
    until_gone(tag, "the end of the Run").await;

    // Retried, `a` runs again where the Run was cloned, and leaves its
    // process again: the second end stops it again.
    post(&f, &format!("/runs/{run_id}/nodes/a/retry"), json!({})).await;
    until_running(tag).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the second end",
        Duration::from_secs(90),
        |r| r["status"] == "completed" && r["nodes"]["a"]["iter"] == 2,
    )
    .await;
    assert_eq!(workspace_of(&f, &run_id).await, workspace, "{run:#}");
    let output = std::fs::read_to_string(
        worktree(&f.daemon, &run_id).join(".pdo/artifacts/a/iter-2/out/output.md"),
    )
    .unwrap();
    assert!(
        output.contains(&workspace.to_string_lossy().to_string()),
        "ran in the clone it kept: {output}"
    );
    until_gone(tag, "the second end of the Run").await;
}

#[tokio::test]
async fn the_embedded_runner_follows_the_same_rule() {
    let tag = &unique("pdo-eor-embedded");
    let _reaper = Reaper(tag);
    let f = fixture([leaves_a_process(tag, false), script("b")], |_| {}).await;
    f.control.runners.answer(Answer::Embedded);
    let run_id = create_run(&f.daemon).await;
    let run = finished(&f, &run_id).await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert!(run.get("runner").is_none(), "embedded: {run:#}");
    until_gone(tag, "the end of the Run").await;

    let tree = worktree(&f.daemon, &run_id);
    assert!(tree.is_dir(), "a Run ended keeps its worktree");
    let left = &unique("pdo-eor-embedded-archived");
    let _left = Reaper(left);
    detached_in(&tree, left);
    until_running(left).await;
    // Forced: its nodes' commits are merged nowhere (a work not retained).
    command(&f, &run_id, json!({ "kind": "cleanup_run", "force": true })).await;
    until_gone(left, "the archive of the Run").await;
    assert!(!tree.exists(), "its worktree goes");
}
