//! The Fusion of a line of work, against real repositories: whether
//! `fork..head` reached its source branch after a merge commit, a
//! fast-forward, a squash or a rebase, and the date of the commit that
//! integrated it.

use std::path::Path;

use pdo_workspace::adapters::git::integration::integration;
use pdo_workspace::domain::integration::Integration;

/// `git` in `dir` at the commit date `date` (author and committer), failing
/// loudly; answers its stdout.
fn git_at(dir: &Path, date: &str, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .env("GIT_COMMITTER_DATE", date)
        .env("GIT_AUTHOR_DATE", date)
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

fn git(dir: &Path, args: &[&str]) -> String {
    git_at(dir, "2026-11-01T10:00:00Z", args)
}

/// A repository on `main` with one commit, and a work branch `run` cut from
/// it; answers the repository and the fork point.
fn repo_with_fork() -> (tempfile::TempDir, String) {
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
    git(repo, &["branch", "run"]);
    (dir, fork)
}

/// Commit `file` = `content` on `branch` at `date`; answers the commit.
fn commit_on(repo: &Path, branch: &str, file: &str, content: &str, date: &str) -> String {
    git(repo, &["checkout", "-q", branch]);
    std::fs::write(repo.join(file), content).unwrap();
    git(repo, &["add", file]);
    git_at(
        repo,
        date,
        &["commit", "-q", "-m", &format!("{file} on {branch}")],
    );
    let sha = git(repo, &["rev-parse", "HEAD"]);
    git(repo, &["checkout", "-q", "main"]);
    sha
}

fn integrated(at: &str) -> Integration {
    Integration::Integrated { at: at.to_string() }
}

#[test]
fn a_work_without_commit_has_nothing_to_integrate() {
    let (dir, fork) = repo_with_fork();
    assert_eq!(
        integration(dir.path(), &fork, "run", "main"),
        Ok(Integration::NoCommits)
    );
}

#[test]
fn a_work_the_source_does_not_hold_is_not_integrated() {
    let (dir, fork) = repo_with_fork();
    let repo = dir.path();
    commit_on(repo, "run", "a.txt", "a\n", "2026-11-02T10:00:00Z");
    commit_on(repo, "main", "other.txt", "x\n", "2026-11-03T10:00:00Z");
    assert_eq!(
        integration(repo, &fork, "run", "main"),
        Ok(Integration::NotIntegrated)
    );
}

#[test]
fn a_merge_commit_integrates_at_its_own_date() {
    let (dir, fork) = repo_with_fork();
    let repo = dir.path();
    commit_on(repo, "run", "a.txt", "a\n", "2026-11-02T10:00:00Z");
    commit_on(repo, "main", "other.txt", "x\n", "2026-11-03T10:00:00Z");
    git_at(
        repo,
        "2026-11-04T09:30:00+02:00",
        &["merge", "-q", "--no-ff", "-m", "merge run", "run"],
    );
    // Later work on the source does not move the date.
    commit_on(repo, "main", "later.txt", "l\n", "2026-11-05T10:00:00Z");
    assert_eq!(
        integration(repo, &fork, "run", "main"),
        Ok(integrated("2026-11-04T07:30:00Z")),
        "the merge commit's date, in UTC"
    );
}

#[test]
fn a_fast_forward_integrates_at_the_date_of_the_head() {
    let (dir, fork) = repo_with_fork();
    let repo = dir.path();
    commit_on(repo, "run", "a.txt", "a\n", "2026-11-02T10:00:00Z");
    commit_on(repo, "run", "b.txt", "b\n", "2026-11-02T11:00:00Z");
    git_at(
        repo,
        "2026-11-06T10:00:00Z",
        &["merge", "-q", "--ff-only", "run"],
    );
    assert_eq!(
        integration(repo, &fork, "run", "main"),
        Ok(integrated("2026-11-02T11:00:00Z"))
    );
    // A merge of another branch on top keeps the head as the integrating
    // commit: it entered the source by the fast-forward.
    git(repo, &["branch", "side", &fork]);
    commit_on(repo, "side", "side.txt", "s\n", "2026-11-07T10:00:00Z");
    git_at(
        repo,
        "2026-11-08T10:00:00Z",
        &["merge", "-q", "--no-ff", "-m", "merge side", "side"],
    );
    assert_eq!(
        integration(repo, &fork, "run", "main"),
        Ok(integrated("2026-11-02T11:00:00Z"))
    );
}

#[test]
fn a_squash_integrates_at_the_date_of_the_squash_commit() {
    let (dir, fork) = repo_with_fork();
    let repo = dir.path();
    commit_on(repo, "run", "a.txt", "a\n", "2026-11-02T10:00:00Z");
    commit_on(repo, "run", "b.txt", "b\n", "2026-11-02T11:00:00Z");
    commit_on(repo, "main", "other.txt", "x\n", "2026-11-03T10:00:00Z");
    git(repo, &["merge", "-q", "--squash", "run"]);
    git_at(
        repo,
        "2026-11-04T12:00:00Z",
        &["commit", "-q", "-m", "squash run"],
    );
    assert_eq!(
        integration(repo, &fork, "run", "main"),
        Ok(integrated("2026-11-04T12:00:00Z"))
    );
}

#[test]
fn a_rebase_integrates_at_the_date_of_the_last_equivalent_commit() {
    let (dir, fork) = repo_with_fork();
    let repo = dir.path();
    commit_on(repo, "run", "a.txt", "a\n", "2026-11-02T10:00:00Z");
    commit_on(repo, "run", "b.txt", "b\n", "2026-11-02T11:00:00Z");
    commit_on(repo, "main", "other.txt", "x\n", "2026-11-03T10:00:00Z");
    // Rebase a copy of the work onto main, then fast-forward main to it.
    git(repo, &["checkout", "-q", "-b", "rebased", "run"]);
    git_at(repo, "2026-11-05T10:00:00Z", &["rebase", "-q", "main"]);
    git(repo, &["checkout", "-q", "main"]);
    git(repo, &["merge", "-q", "--ff-only", "rebased"]);
    assert_eq!(
        integration(repo, &fork, "run", "main"),
        Ok(integrated("2026-11-05T10:00:00Z"))
    );
}

#[test]
fn a_partial_rebase_is_not_integrated() {
    let (dir, fork) = repo_with_fork();
    let repo = dir.path();
    let first = commit_on(repo, "run", "a.txt", "a\n", "2026-11-02T10:00:00Z");
    commit_on(repo, "run", "b.txt", "b\n", "2026-11-02T11:00:00Z");
    commit_on(repo, "main", "other.txt", "x\n", "2026-11-03T10:00:00Z");
    git(repo, &["cherry-pick", &first]);
    assert_eq!(
        integration(repo, &fork, "run", "main"),
        Ok(Integration::NotIntegrated)
    );
}

#[test]
fn git_that_cannot_tell_is_an_error_never_not_integrated() {
    let (dir, fork) = repo_with_fork();
    let repo = dir.path();
    commit_on(repo, "run", "a.txt", "a\n", "2026-11-02T10:00:00Z");
    let gone = dir.path().join("nowhere");
    assert!(integration(&gone, &fork, "run", "main").is_err());
    assert!(integration(repo, &fork, "run", "no-such-branch").is_err());
    assert!(integration(
        repo,
        &fork,
        "0123456789abcdef0123456789abcdef01234567",
        "main"
    )
    .is_err());
    assert!(integration(repo, &fork, "--output=x", "main").is_err());
}

#[test]
fn a_work_without_commit_has_nothing_to_integrate_even_once_its_source_is_deleted() {
    let (dir, fork) = repo_with_fork();
    let repo = dir.path();
    git(repo, &["branch", "integration/x", "main"]);
    git(repo, &["branch", "-D", "integration/x"]);
    assert_eq!(
        integration(repo, &fork, "run", "integration/x"),
        Ok(Integration::NoCommits)
    );
}

/// Thousands of commits on the source since the fork: their patches overflow
/// a pipe both ways, and the read still answers.
#[test]
fn a_source_that_moved_a_lot_since_the_fork_is_still_read() {
    let (dir, fork) = repo_with_fork();
    let repo = dir.path();
    commit_on(repo, "run", "a.txt", "a\n", "2026-11-02T10:00:00Z");
    let mut stream = String::new();
    for i in 0..2000 {
        let content = format!("line {i}\n");
        let from = if i == 0 {
            format!("from {fork}\n")
        } else {
            String::new()
        };
        stream.push_str(&format!(
            "commit refs/heads/main\ncommitter T <t@t> {} +0000\ndata 3\nc{}\n{from}M 644 inline f{i}.txt\ndata {}\n{content}\n",
            1_700_000_000 + i,
            i % 10,
            content.len()
        ));
    }
    let mut child = std::process::Command::new("git")
        .args(["fast-import", "--quiet", "--force"])
        .current_dir(repo)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(
        integration(repo, &fork, "run", "main"),
        Ok(Integration::NotIntegrated)
    );
}
