//! A Run's folder removed while a node works, then recreated by the node writing
//! into it again: the folder is now a plain subfolder of the user's repository,
//! and git answers every question there with the user's repository. No delivery
//! may write a commit in it.

use std::path::{Path, PathBuf};

use pdo_workspace::adapters::git::worktrees::*;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The user's repository on `main`, with work in progress: a modified tracked
/// file and an untracked one, the two things a stray `git add -A` takes.
fn user_repo_with_pending_work(dir: &Path, ignore_pdo: bool) {
    git(dir, &["init", "-b", "main"]);
    git(dir, &["config", "user.email", "test@test.com"]);
    git(dir, &["config", "user.name", "Test"]);
    std::fs::write(dir.join("tracked.txt"), "v1\n").unwrap();
    if ignore_pdo {
        std::fs::write(dir.join(".gitignore"), ".pdo/\n").unwrap();
    }
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-m", "initial"]);
    std::fs::write(dir.join("tracked.txt"), "v2, unfinished\n").unwrap();
    std::fs::write(dir.join("untracked_secret.env"), "TOKEN=1\n").unwrap();
}

/// What must not move: the user's branch tip and the full state of their index
/// and working tree.
fn user_state(repo: &Path) -> (String, String) {
    (
        git(repo, &["rev-parse", "main"]),
        git(repo, &["status", "--porcelain", "--untracked-files=all"]),
    )
}

/// Remove a folder and recreate it with a file, as an agent writing its output
/// with `mkdir -p` would.
fn recreate_with_output(dir: &Path) {
    std::fs::remove_dir_all(dir).unwrap();
    let out = dir.join(".pdo/artifacts/n1/iter-1/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("output.md"), "done\n").unwrap();
}

fn run_worktree(repo: &Path, run_id: &str) -> (PathBuf, String) {
    let wt = repo.join(".pdo/runs").join(run_id).join("worktree");
    let branch = format!("pdo/run-{run_id}");
    create_worktree(repo, &wt, &branch, "HEAD").unwrap();
    (wt, branch)
}

#[test]
fn is_worktree_root_tells_a_worktree_root_from_a_folder_inside_a_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    user_repo_with_pending_work(repo, false);
    let (wt, _) = run_worktree(repo, "r1");
    let sub = repo.join("sub");
    std::fs::create_dir(&sub).unwrap();

    assert!(is_worktree_root(repo), "the repository's own root");
    assert!(is_worktree_root(&wt), "a linked Run worktree");
    assert!(
        !is_worktree_root(&sub),
        "a plain subfolder of the repository"
    );

    recreate_with_output(&wt);
    assert!(
        is_git_worktree(&wt),
        "git still answers inside the user's repo"
    );
    assert!(
        !is_worktree_root(&wt),
        "a Run worktree deleted then recreated"
    );

    assert!(!is_worktree_root(&repo.join("nope")), "a missing path");
    let outside = tempfile::tempdir().unwrap();
    assert!(
        !is_worktree_root(outside.path()),
        "a folder outside any repo"
    );
}

fn assert_refuses_in_a_recreated_run_folder(ignore_pdo: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    user_repo_with_pending_work(repo, ignore_pdo);
    let (wt, _) = run_worktree(repo, "r1");
    recreate_with_output(&wt);
    let before = user_state(repo);

    let err = stage_and_commit(
        &wt,
        &DeliveryLabel::of_node("n1", 1),
        &CommitIdentity::default(),
    )
    .expect_err("a recreated Run folder must refuse the delivery");

    let message = format!("{err:#}");
    assert!(message.contains(&wt.display().to_string()), "{message}");
    assert!(
        message.contains("not the root of a git worktree"),
        "{message}"
    );
    assert_eq!(
        user_state(repo),
        before,
        "the user's repository is untouched"
    );
}

#[test]
fn stage_and_commit_refuses_a_folder_recreated_inside_the_user_repo() {
    assert_refuses_in_a_recreated_run_folder(false);
}

#[test]
fn stage_and_commit_refuses_a_recreated_folder_even_when_pdo_is_ignored() {
    assert_refuses_in_a_recreated_run_folder(true);
}

#[test]
fn deliver_node_work_in_place_refuses_a_recreated_run_worktree() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    user_repo_with_pending_work(repo, false);
    let (wt, _) = run_worktree(repo, "r1");
    recreate_with_output(&wt);
    let before = user_state(repo);

    let result = deliver_node_work(
        &wt,
        &wt,
        false,
        "unused",
        &DeliveryLabel::of_node("n1", 1),
        None,
        &CommitIdentity::default(),
    );

    assert!(result.is_err(), "the in-place delivery is refused");
    assert_eq!(user_state(repo), before);
}

#[test]
fn an_isolated_delivery_refuses_when_the_run_worktree_was_recreated() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    user_repo_with_pending_work(repo, false);
    let (wt, branch) = run_worktree(repo, "r1");
    let sub_wt = sub_worktree_path(repo, "r1", "n1", 1);
    let sub_branch = sub_worktree_branch("r1", "n1", 1);
    create_sub_worktree(repo, &sub_wt, &sub_branch, &branch).unwrap();
    std::fs::write(sub_wt.join("work.rs"), "pub fn work() {}\n").unwrap();
    let sub_tip = git(repo, &["rev-parse", &sub_branch]);
    recreate_with_output(&wt);
    let before = user_state(repo);

    let result = deliver_node_work(
        &wt,
        &sub_wt,
        true,
        &sub_branch,
        &DeliveryLabel::of_node("n1", 1),
        None,
        &CommitIdentity::default(),
    );

    let message = format!("{:#}", result.expect_err("refused before any merge"));
    assert!(
        message.contains("not the root of a git worktree"),
        "{message}"
    );
    assert_eq!(user_state(repo), before, "main is not fast-forwarded");
    assert_eq!(git(repo, &["rev-parse", &sub_branch]), sub_tip);
    assert_eq!(
        git(&sub_wt, &["status", "--porcelain"]),
        "?? work.rs\n",
        "the node's work stays on disk, uncommitted"
    );
}

#[test]
fn an_isolated_delivery_refuses_when_its_sub_worktree_was_recreated() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    user_repo_with_pending_work(repo, false);
    let (wt, branch) = run_worktree(repo, "r1");
    let sub_wt = sub_worktree_path(repo, "r1", "n1", 1);
    let sub_branch = sub_worktree_branch("r1", "n1", 1);
    create_sub_worktree(repo, &sub_wt, &sub_branch, &branch).unwrap();
    recreate_with_output(&sub_wt);
    let run_tip = git(repo, &["rev-parse", &branch]);
    let before = user_state(repo);

    let result = deliver_node_work(
        &wt,
        &sub_wt,
        true,
        &sub_branch,
        &DeliveryLabel::of_node("n1", 1),
        None,
        &CommitIdentity::default(),
    );

    assert!(result.is_err(), "the isolated delivery is refused");
    assert_eq!(user_state(repo), before);
    assert_eq!(git(repo, &["rev-parse", &branch]), run_tip);
}

/// The whole Run folder removed, the agent writing back into its own cwd: only
/// the sub-worktree's path comes back, the Run worktree is gone. The refusal must
/// name the guard, not a raw git error on the missing folder.
#[test]
fn an_isolated_delivery_refuses_with_the_guard_when_the_whole_run_folder_was_removed() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    user_repo_with_pending_work(repo, false);
    let (wt, branch) = run_worktree(repo, "r1");
    let sub_wt = sub_worktree_path(repo, "r1", "n1", 1);
    let sub_branch = sub_worktree_branch("r1", "n1", 1);
    create_sub_worktree(repo, &sub_wt, &sub_branch, &branch).unwrap();
    let run_tip = git(repo, &["rev-parse", &branch]);
    std::fs::remove_dir_all(repo.join(".pdo/runs/r1")).unwrap();
    std::fs::create_dir_all(&sub_wt).unwrap();
    std::fs::write(sub_wt.join("work.rs"), "pub fn work() {}\n").unwrap();
    assert!(!wt.exists(), "the Run worktree stays gone");
    let before = user_state(repo);

    let result = deliver_node_work(
        &wt,
        &sub_wt,
        true,
        &sub_branch,
        &DeliveryLabel::of_node("n1", 1),
        None,
        &CommitIdentity::default(),
    );

    let message = format!("{:#}", result.expect_err("refused before any git write"));
    assert!(message.contains(&wt.display().to_string()), "{message}");
    assert!(
        message.contains("not the root of a git worktree"),
        "{message}"
    );
    assert_eq!(
        user_state(repo),
        before,
        "the user's repository is untouched"
    );
    assert_eq!(git(repo, &["rev-parse", &branch]), run_tip);
}
