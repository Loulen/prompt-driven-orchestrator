use std::time::Duration;

use pdo_extension_api::{ReferenceRepos, RunnerModeArgs};

use super::{dead_pane_grace, RunnerModeOptions};

fn args(list: &[&str]) -> RunnerModeArgs {
    RunnerModeArgs::new(list.iter().map(|s| s.to_string()).collect())
}

#[test]
fn the_options_of_pdo_runner_are_read_from_its_command_line() {
    let options = RunnerModeOptions::from_args(&args(&[
        "--root",
        "/r",
        "--name=r1",
        "--heartbeat-ms",
        "200",
        "--tmux-cmd",
        "exec true",
        "--connect",
        "127.0.0.1:1",
    ]))
    .unwrap();
    assert_eq!(options.root, std::path::PathBuf::from("/r"));
    assert_eq!(options.name, "r1");
    assert_eq!(options.heartbeat, Duration::from_millis(200));
    assert_eq!(options.resend, Duration::from_millis(15_000));
    assert_eq!(options.tmux_cmd_override.as_deref(), Some("exec true"));
}

#[test]
fn a_duration_that_is_no_number_is_refused_naming_it() {
    let err =
        RunnerModeOptions::from_args(&args(&["--root", "/r", "--resend-ms", "soon"])).unwrap_err();
    assert!(err.to_string().contains("--resend-ms"), "{err}");
}

#[tokio::test]
async fn without_a_transport_pdo_runner_refuses_to_start() {
    let dir = tempfile::tempdir().unwrap();
    let options =
        RunnerModeOptions::from_args(&args(&["--root", &dir.path().to_string_lossy()])).unwrap();
    let err = super::serve(options, |_| None).await.unwrap_err();
    assert!(err.to_string().contains("runner_transport"), "{err}");
}

struct Mute;

impl pdo_extension_api::FrameLink for Mute {
    fn send(
        &self,
        _frame: pdo_extension_api::RunnerFrame,
    ) -> Result<(), pdo_extension_api::LinkDown> {
        Ok(())
    }
}

#[tokio::test]
async fn a_closed_link_is_opened_again_and_the_runner_stops_only_when_it_cannot_be() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    let options = RunnerModeOptions::from_args(&args(&[
        "--root",
        &dir.path().to_string_lossy(),
        "--reconnect-ms",
        "300",
    ]))
    .unwrap();
    let opened = Arc::new(AtomicUsize::new(0));
    let counter = opened.clone();
    super::serve(options, move |inbound| {
        // Two links, each closed by the daemon's side at once; then none.
        if counter.fetch_add(1, Ordering::SeqCst) >= 2 {
            return None;
        }
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            inbound.closed("the daemon went away");
        });
        Some(Box::new(Mute) as Box<dyn pdo_extension_api::FrameLink>)
    })
    .await
    .unwrap();
    assert!(
        opened.load(Ordering::SeqCst) >= 3,
        "linked twice, then tried again"
    );
}

fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn a_clone_kept_by_the_runner_restarts_from_the_commit_the_daemon_names() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, bare, root) = (
        dir.path().join("repo"),
        dir.path().join("remote.git"),
        dir.path().join("root"),
    );
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]);
    git(dir.path(), &["init", "-q", "--bare", "remote.git"]);
    let run = "20261201-000001-abc0001";
    let branch = format!("pdo/run-{run}");
    git(&repo, &["branch", &branch]);
    git(
        &repo,
        &[
            "push",
            "-q",
            &bare.to_string_lossy(),
            &format!("{branch}:{branch}"),
        ],
    );
    let pushed = git(&repo, &["rev-parse", &branch]);
    let prepare = crate::domain::contract::PrepareRun {
        run_id: run.into(),
        clone_url: bare.to_string_lossy().to_string(),
        branch: branch.clone(),
        fork_sha: Some(pushed.clone()),
        git_env: vec![],
        identity: Default::default(),
        reset_to: None,
    };
    let references = super::reference::ReferenceStore::new(&root, ReferenceRepos::DEFAULT);
    let (workspace, _) = super::clone::clone_run(&root, &references, &prepare).unwrap();
    let worktree = pdo_workspace::domain::worktree_layout::worktree_dir_for_run(&workspace, run);
    assert_eq!(git(&worktree, &["rev-parse", "HEAD"]), pushed);

    // The node commits there, never pushes; its Runner is lost and comes
    // back with its disk.
    git(
        &worktree,
        &["commit", "-q", "--allow-empty", "-m", "unpushed"],
    );
    assert_ne!(git(&worktree, &["rev-parse", "HEAD"]), pushed);
    std::fs::write(worktree.join("left.txt"), "untracked").unwrap();
    std::fs::create_dir_all(worktree.join(".pdo/artifacts")).unwrap();
    std::fs::write(worktree.join(".pdo/artifacts/kept.md"), "output").unwrap();

    let relaunch = crate::domain::contract::PrepareRun {
        reset_to: Some(pushed.clone()),
        ..prepare
    };
    super::clone::clone_run(&root, &references, &relaunch).unwrap();
    assert_eq!(
        git(&worktree, &["rev-parse", "HEAD"]),
        pushed,
        "the relaunch starts from the last pushed commit"
    );
    assert!(!git(&worktree, &["log", "--format=%s"]).contains("unpushed"));
    assert!(
        !worktree.join("left.txt").exists(),
        "what it left untracked goes"
    );
    assert!(
        worktree.join(".pdo/artifacts/kept.md").exists(),
        "its artifacts stay"
    );
}

/// A clone the Runner fails leaves nothing on its disk (CORE-405 FP): the Run
/// does not exist, so neither does its directory under the Runner's root.
#[test]
fn a_clone_that_fails_leaves_no_directory_behind() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, bare, root) = (
        dir.path().join("repo"),
        dir.path().join("remote.git"),
        dir.path().join("root"),
    );
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]);
    git(dir.path(), &["init", "-q", "--bare", "remote.git"]);
    git(&repo, &["push", "-q", &bare.to_string_lossy(), "main:main"]);
    let run = "20261201-000002-abc0002";
    // The clone works; the Run's branch is not on the remote.
    let prepare = crate::domain::contract::PrepareRun {
        run_id: run.into(),
        clone_url: bare.to_string_lossy().to_string(),
        branch: format!("pdo/run-{run}"),
        fork_sha: None,
        git_env: vec![],
        identity: Default::default(),
        reset_to: None,
    };
    let references = super::reference::ReferenceStore::new(&root, ReferenceRepos::DEFAULT);
    assert!(super::clone::clone_run(&root, &references, &prepare).is_err());
    assert!(
        !root.join(run).exists(),
        "the failed clone is removed from the Runner's disk"
    );
}

/// A dead pane waits for many beats, however slow: tmux never closes it
/// before a beat read its exit and its last lines (CORE-399).
#[test]
fn a_dead_pane_waits_for_many_beats() {
    assert_eq!(
        dead_pane_grace(Duration::from_millis(200)),
        Duration::from_secs(60)
    );
    assert_eq!(
        dead_pane_grace(Duration::from_secs(5)),
        Duration::from_secs(60)
    );
    assert_eq!(
        dead_pane_grace(Duration::from_secs(10)),
        Duration::from_secs(120)
    );
}
