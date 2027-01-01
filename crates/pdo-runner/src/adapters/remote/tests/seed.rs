//! The seed before a launch on a provided Runner: an artifact the daemon
//! wrote on its own (an injection) replaces the Runner's copy, once; the rest
//! only fills what the Runner is missing (CORE-503, ADR-0114 §15).

use std::path::{Path, PathBuf};

use pdo_workspace::adapters::fs::injected_ledger;

use super::fake::*;
use crate::adapters::files;
use crate::application::Runner;
use crate::domain::contract::{AttemptKey, FileBlob, ResumeCommand, RunnerRequest};

pub(super) const RUN: &str = "20261209-000001-abc0503";
pub(super) const A_OUT: &str = "A/iter-1/out/output.md";

pub(super) fn worktree(w: &World) -> PathBuf {
    w.repo.path().join(".pdo/runs").join(RUN).join("worktree")
}

pub(super) fn artifacts(w: &World) -> PathBuf {
    worktree(w).join(".pdo/artifacts")
}

pub(super) fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The copy of the Run's artifacts on the fake Runner, rooted like the
/// daemon's repository.
pub(super) fn on_runner(runner: &Path, rel: &str) -> PathBuf {
    runner
        .join(".pdo/runs")
        .join(RUN)
        .join("worktree/.pdo/artifacts")
        .join(rel)
}

/// Apply every `Seed` the fake Runner received since `from`, as the Runner
/// side does (`runner_mode/handle.rs`). Returns how many there were.
pub(super) fn apply_seeds(w: &World, runner: &Path, from: usize) -> usize {
    let seeds: Vec<Vec<FileBlob>> = w.end.requests.lock().unwrap()[from..]
        .iter()
        .filter_map(|r| match r {
            RunnerRequest::Seed { files, .. } => Some(files.clone()),
            _ => None,
        })
        .collect();
    for blobs in &seeds {
        files::write_all(runner, blobs).unwrap();
    }
    seeds.len()
}

pub(super) async fn launch(w: &World) -> anyhow::Result<()> {
    let registry = w.registry.clone();
    let cmd = command(RUN, worktree(w), String::new());
    tokio::task::spawn_blocking(move || registry.launch_node(&cmd).map(|_| ()))
        .await
        .unwrap()
        .map_err(|e| anyhow::anyhow!("{e:?}"))
}

pub(super) fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_artifact_injected_on_the_daemon_replaces_the_runners_copy() {
    let w = world();
    assigned(&w, RUN);
    let runner = tempfile::tempdir().unwrap();
    put(&on_runner(runner.path(), A_OUT), "OLD from A");
    put(&artifacts(&w).join(A_OUT), "NEW injected");
    injected_ledger::record(&worktree(&w), Path::new(A_OUT)).unwrap();

    launch(&w).await.unwrap();
    assert_eq!(apply_seeds(&w, runner.path(), 0), 1);

    assert_eq!(read(&on_runner(runner.path(), A_OUT)), "NEW injected");
    assert!(
        injected_ledger::pending(&worktree(&w)).is_empty(),
        "a shipped injection leaves the ledger"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_output_not_injected_is_never_overwritten() {
    let w = world();
    assigned(&w, RUN);
    let runner = tempfile::tempdir().unwrap();
    put(&on_runner(runner.path(), A_OUT), "fresher on the Runner");
    put(&artifacts(&w).join(A_OUT), "older on the daemon");
    put(&on_runner(runner.path(), "_input/output.md"), "old input");
    put(&artifacts(&w).join("_input/output.md"), "new input");

    launch(&w).await.unwrap();
    apply_seeds(&w, runner.path(), 0);

    assert_eq!(
        read(&on_runner(runner.path(), A_OUT)),
        "fresher on the Runner"
    );
    assert_eq!(
        read(&on_runner(runner.path(), "_input/output.md")),
        "new input"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_injection_is_shipped_once() {
    let w = world();
    assigned(&w, RUN);
    let runner = tempfile::tempdir().unwrap();
    put(&artifacts(&w).join(A_OUT), "NEW injected");
    injected_ledger::record(&worktree(&w), Path::new(A_OUT)).unwrap();
    launch(&w).await.unwrap();
    let seen = w.end.requests.lock().unwrap().len();
    apply_seeds(&w, runner.path(), 0);

    // The Runner's node rewrites it afterwards: the next seed leaves it.
    put(&on_runner(runner.path(), A_OUT), "rewritten on the Runner");
    launch(&w).await.unwrap();
    assert_eq!(apply_seeds(&w, runner.path(), seen), 1);
    assert_eq!(
        read(&on_runner(runner.path(), A_OUT)),
        "rewritten on the Runner"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_seed_keeps_the_injection_pending() {
    let w = world();
    assigned(&w, RUN);
    let runner = tempfile::tempdir().unwrap();
    put(&on_runner(runner.path(), A_OUT), "OLD from A");
    put(&artifacts(&w).join(A_OUT), "NEW injected");
    injected_ledger::record(&worktree(&w), Path::new(A_OUT)).unwrap();

    *w.end.refuse_seed.lock().unwrap() = true;
    assert!(launch(&w).await.is_err());
    assert_eq!(
        injected_ledger::pending(&worktree(&w))
            .into_keys()
            .collect::<Vec<_>>(),
        [A_OUT]
    );

    *w.end.refuse_seed.lock().unwrap() = false;
    let seen = w.end.requests.lock().unwrap().len();
    launch(&w).await.unwrap();
    apply_seeds(&w, runner.path(), seen);
    assert_eq!(read(&on_runner(runner.path(), A_OUT)), "NEW injected");
    assert!(injected_ledger::pending(&worktree(&w)).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resume_and_an_infra_session_also_ship_a_pending_injection() {
    let w = world();
    assigned(&w, RUN);
    let runner = tempfile::tempdir().unwrap();
    put(&on_runner(runner.path(), A_OUT), "OLD from A");
    put(&artifacts(&w).join(A_OUT), "NEW for the resume");
    injected_ledger::record(&worktree(&w), Path::new(A_OUT)).unwrap();

    let registry = w.registry.clone();
    let resume = ResumeCommand {
        key: AttemptKey::new(RUN, "n", 1, 1),
        session: format!("pdo-{RUN}-n-iter-1"),
        working_dir: worktree(&w),
        harness: Box::new(pdo_harness::registry::resolve("claude").unwrap()),
        effort: None,
        session_id: None,
        sandbox: None,
        turn_end_hook: false,
        interactive: false,
        session_env: vec![],
        message: None,
        model: None,
        hosted: None,
    };
    tokio::task::spawn_blocking(move || registry.resume_node(&resume))
        .await
        .unwrap()
        .unwrap();
    apply_seeds(&w, runner.path(), 0);
    assert_eq!(read(&on_runner(runner.path(), A_OUT)), "NEW for the resume");

    put(&artifacts(&w).join(A_OUT), "NEW for the infra session");
    injected_ledger::record(&worktree(&w), Path::new(A_OUT)).unwrap();
    let seen = w.end.requests.lock().unwrap().len();
    let registry = w.registry.clone();
    let cmd = command(RUN, worktree(&w), String::new());
    tokio::task::spawn_blocking(move || registry.launch_infra_session(&cmd))
        .await
        .unwrap()
        .unwrap();
    apply_seeds(&w, runner.path(), seen);
    assert_eq!(
        read(&on_runner(runner.path(), A_OUT)),
        "NEW for the infra session"
    );
    assert!(injected_ledger::pending(&worktree(&w)).is_empty());
}

/// CORE-507: the skills delivered into an isolated node's folder of the
/// mirror are shipped and named, relative to the root, so the Runner
/// excludes them from git in its sub-worktree.
#[tokio::test(flavor = "multi_thread")]
async fn the_skills_delivered_into_the_working_directory_are_named_in_the_seed() {
    let w = world();
    assigned(&w, RUN);
    let sub = w
        .repo
        .path()
        .join(".pdo/runs")
        .join(RUN)
        .join("nodes/n/iter-1");
    put(&sub.join(".agents/skills/tdd/SKILL.md"), "tdd");
    std::fs::create_dir_all(sub.join(".claude/skills")).unwrap();
    std::os::unix::fs::symlink("../../.agents/skills/tdd", sub.join(".claude/skills/tdd")).unwrap();

    let registry = w.registry.clone();
    let cmd = command(RUN, sub, String::new());
    tokio::task::spawn_blocking(move || registry.launch_node(&cmd).map(|_| ()))
        .await
        .unwrap()
        .unwrap();

    let skills = w
        .end
        .requests
        .lock()
        .unwrap()
        .iter()
        .find_map(|r| match r {
            RunnerRequest::Seed { skills, .. } => skills.clone(),
            _ => None,
        })
        .expect("a seed naming the skills");
    assert_eq!(skills.worktree, format!(".pdo/runs/{RUN}/nodes/n/iter-1"));
    assert_eq!(skills.paths, [".agents/skills/tdd", ".claude/skills/tdd"]);
}

/// CORE-507: the mirror empties its own folder of a sub-worktree, never a
/// checkout a Runner works in (rooted where the daemon is, or seeing its
/// disk through a mount).
#[test]
fn only_the_mirrors_own_folder_of_a_sub_worktree_is_emptied() {
    use super::super::workspaces::is_mirror_folder;
    use crate::domain::placement::Placement;
    let daemon = tempfile::tempdir().unwrap();
    let dir = daemon
        .path()
        .join(".pdo/runs")
        .join(RUN)
        .join("nodes/n/iter-1");
    std::fs::create_dir_all(&dir).unwrap();
    let elsewhere = Placement::new(daemon.path(), "/runner");
    assert!(is_mirror_folder(&elsewhere, &dir));
    assert!(!is_mirror_folder(
        &Placement::new(daemon.path(), daemon.path()),
        &dir
    ));
    std::fs::write(dir.join(".git"), "gitdir: /somewhere\n").unwrap();
    assert!(
        !is_mirror_folder(&elsewhere, &dir),
        "a checkout is the Runner's"
    );
}
