//! The git reads behind the **Travail retenu** of a Run, against real
//! repositories: the branches that hold a commit, the commits of a line of
//! work, the uncommitted paths of a worktree.

use std::path::Path;

use pdo_workspace::adapters::git::retention::{
    commits_between, refs_containing, uncommitted_paths, unheld_commits, unpushed_commits,
};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A repository on `main` with one commit; answers it and its fork point.
fn repo() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.email", "test@test.com"]);
    git(repo, &["config", "user.name", "Test"]);
    git(repo, &["config", "commit.gpgsign", "false"]);
    std::fs::write(repo.join("README.md"), "# test\n").unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "-q", "-m", "initial"]);
    let fork = git(repo, &["rev-parse", "HEAD"]);
    (dir, fork)
}

fn commit(repo: &Path, file: &str, subject: &str) -> String {
    std::fs::write(repo.join(file), subject).unwrap();
    git(repo, &["add", file]);
    git(repo, &["commit", "-q", "-m", subject]);
    git(repo, &["rev-parse", "HEAD"])
}

#[test]
fn the_branches_holding_a_commit_are_listed_by_full_name() {
    let (dir, _) = repo();
    let repo = dir.path();
    git(repo, &["checkout", "-q", "-b", "pdo/run-r1"]);
    let head = commit(repo, "a.txt", "work");
    git(repo, &["branch", "integration/story"]);
    let mut refs = refs_containing(repo, &head).unwrap();
    refs.sort();
    assert_eq!(
        refs,
        ["refs/heads/integration/story", "refs/heads/pdo/run-r1"]
    );
}

#[test]
fn a_commit_no_branch_holds_has_no_ref() {
    let (dir, _) = repo();
    let repo = dir.path();
    git(repo, &["checkout", "-q", "--detach"]);
    let head = commit(repo, "a.txt", "detached");
    assert_eq!(refs_containing(repo, &head).unwrap(), Vec::<String>::new());
}

#[test]
fn an_unknown_commit_is_an_error_never_an_empty_list() {
    let (dir, _) = repo();
    assert!(refs_containing(dir.path(), &"0".repeat(40)).is_err());
    assert!(refs_containing(dir.path(), "--all").is_err());
}

#[test]
fn the_commits_of_a_line_of_work_come_newest_first_with_their_subject() {
    let (dir, fork) = repo();
    let repo = dir.path();
    let first = commit(repo, "a.txt", "first change");
    let second = commit(repo, "b.txt", "second change");
    assert_eq!(
        commits_between(repo, &fork, &second).unwrap(),
        [
            (second.clone(), "second change".to_string()),
            (first, "first change".to_string()),
        ]
    );
    assert_eq!(commits_between(repo, &second, &second).unwrap(), []);
    assert!(commits_between(repo, "nope", &second).is_err());
}

#[test]
fn the_uncommitted_paths_count_staged_modified_and_untracked_files_but_not_pdo() {
    let (dir, _) = repo();
    let repo = dir.path();
    assert_eq!(uncommitted_paths(repo).unwrap(), Vec::<String>::new());
    std::fs::write(repo.join("README.md"), "changed\n").unwrap();
    std::fs::write(repo.join("staged.txt"), "s").unwrap();
    git(repo, &["add", "staged.txt"]);
    std::fs::create_dir_all(repo.join("new dir")).unwrap();
    std::fs::write(repo.join("new dir/untracked.txt"), "u").unwrap();
    std::fs::create_dir_all(repo.join(".pdo/artifacts")).unwrap();
    std::fs::write(repo.join(".pdo/artifacts/out.md"), "o").unwrap();
    std::fs::write(repo.join("ignored.log"), "i").unwrap();
    std::fs::write(repo.join(".git/info/exclude"), "*.log\n").unwrap();
    let mut paths = uncommitted_paths(repo).unwrap();
    paths.sort();
    assert_eq!(paths, ["README.md", "new dir/untracked.txt", "staged.txt"]);
}

#[test]
fn the_uncommitted_paths_of_a_folder_outside_git_are_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert!(uncommitted_paths(dir.path()).is_err());
}

/// A clone of `origin`'s `main`, as a Runner clones a Run.
fn clone_of(origin: &Path) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["clone", "-q", &origin.to_string_lossy(), "."]);
    git(dir.path(), &["config", "user.email", "test@test.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["config", "commit.gpgsign", "false"]);
    dir
}

#[test]
fn a_fresh_clone_has_no_unpushed_commit() {
    let (origin, _) = repo();
    let clone = clone_of(origin.path());
    assert_eq!(unpushed_commits(clone.path(), &[]).unwrap(), vec![]);
}

#[test]
fn the_commits_no_remote_branch_nor_pushed_commit_holds_are_unpushed_newest_first() {
    let (origin, _) = repo();
    let clone = clone_of(origin.path());
    let pushed = commit(clone.path(), "a.txt", "pushed by url");
    let first = commit(clone.path(), "b.txt", "left behind");
    let second = commit(clone.path(), "c.txt", "left behind too");
    let unpushed = unpushed_commits(clone.path(), std::slice::from_ref(&pushed)).unwrap();
    assert_eq!(
        unpushed,
        vec![
            (second, "left behind too".to_string()),
            (first, "left behind".to_string()),
        ]
    );
    // A pushed commit the clone does not know is ignored, never an error.
    let unknown = "0123456789abcdef0123456789abcdef01234567".to_string();
    assert_eq!(
        unpushed_commits(clone.path(), &[unknown, pushed])
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn a_folder_outside_any_repository_is_unreadable() {
    let dir = tempfile::tempdir().unwrap();
    assert!(unpushed_commits(dir.path(), &[]).is_err());
}

#[test]
fn a_commit_a_branch_holds_is_held_except_by_the_branch_of_an_isolated_node() {
    let (origin, _) = repo();
    let clone = clone_of(origin.path());
    let head = commit(clone.path(), "a.txt", "left behind");
    git(clone.path(), &["checkout", "-q", "--detach"]);
    git(clone.path(), &["branch", "-f", "main", "origin/main"]);
    git(clone.path(), &["branch", "pdo/sub-r-w-iter-1", &head]);
    let left = vec![(head.clone(), "left behind".to_string())];
    assert_eq!(unheld_commits(clone.path(), &head, &[]).unwrap(), left);
    git(clone.path(), &["branch", "kept", &head]);
    assert_eq!(unheld_commits(clone.path(), &head, &[]).unwrap(), vec![]);
    assert!(unheld_commits(clone.path(), "--all", &[]).is_err());
}
