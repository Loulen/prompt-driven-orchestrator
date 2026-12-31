//! The embedded Runner's read-only probes: git reads on the daemon's disk.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use pdo_workspace::adapters::git::{
    fetch_head, integration, repository, retention, revisions, worktrees,
};

use super::EmbeddedRunner;
use crate::application::reads::{GitError, Integration, Reads};

/// The Run's plumbing, never part of a diff a person reads.
const EXCLUDE_PDO: &str = ":(exclude).pdo/";

impl Reads for EmbeddedRunner {
    fn rev_parse(&self, repo: &Path, rev: &str) -> Option<String> {
        revisions::rev_parse(repo, rev)
    }

    fn rev_parse_verified(&self, dir: &Path, rev: &str) -> anyhow::Result<String> {
        worktrees::rev_parse_verified(dir, rev)
    }

    fn snapshot_worktree(&self, worktree: &Path) -> Result<String, GitError> {
        revisions::snapshot_worktree(worktree)
    }

    fn file_at_ref(&self, repo: &Path, rev: &str, path: &str) -> Result<Vec<u8>, GitError> {
        revisions::file_at_ref(repo, rev, path)
    }

    fn is_git_worktree(&self, dir: &Path) -> bool {
        worktrees::is_git_worktree(dir)
    }

    fn has_tracked_changes(&self, worktree: &Path) -> anyhow::Result<bool> {
        worktrees::worktree_has_tracked_changes(worktree)
    }

    /// Best-effort: a missing branch or a non-repo answers `false`.
    fn branch_is_merged_into(&self, repo: &Path, branch: &str, into: &str) -> bool {
        std::process::Command::new("git")
            .args(["merge-base", "--is-ancestor", branch, into])
            .current_dir(repo)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn diff(&self, repo: &Path, left: &str, right: &str) -> anyhow::Result<Result<String, String>> {
        let output = std::process::Command::new("git")
            .args(["diff", left, right, "--", ".", EXCLUDE_PDO])
            .current_dir(repo)
            .output()?;
        if output.status.success() {
            Ok(Ok(String::from_utf8_lossy(&output.stdout).into_owned()))
        } else {
            Ok(Err(String::from_utf8_lossy(&output.stderr).into_owned()))
        }
    }

    fn diff_numstat(&self, repo: &Path, range: &str) -> Option<String> {
        let output = std::process::Command::new("git")
            // A literal pathspec argv element, no shell.
            .args(["diff", "--numstat", range, "--", ".", EXCLUDE_PDO])
            .current_dir(repo)
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn tracked_paths(&self, dir: &Path, rel: &str, modified: bool) -> Option<HashSet<PathBuf>> {
        let mut cmd = std::process::Command::new("git");
        cmd.arg("ls-files").arg("-z");
        if modified {
            cmd.arg("-m");
        }
        let output = cmd.args(["--", rel]).current_dir(dir).output().ok()?;
        if !output.status.success() {
            return None;
        }
        Some(
            output
                .stdout
                .split(|b| *b == 0)
                .filter(|p| !p.is_empty())
                .map(|p| dir.join(String::from_utf8_lossy(p).as_ref()))
                .collect(),
        )
    }

    fn count_commits(&self, repo: &Path, from: &str, to: &str) -> Option<u32> {
        repository::count_commits(repo, from, to)
    }

    fn last_fetch_at(&self, repo: &Path) -> Option<String> {
        fetch_head::last_fetch_at(repo)
    }

    fn ref_exists(&self, repo: &Path, fullref: &str) -> bool {
        repository::ref_exists(repo, fullref)
    }

    fn upstream_of(&self, repo: &Path, branch: &str) -> Option<String> {
        repository::upstream_of(repo, branch)
    }

    fn validate_target_repo(&self, path: &str) -> Result<PathBuf, String> {
        repository::validate_target_repo(path)
    }

    fn validate_source_branch(&self, repo: &Path, branch: &str) -> Result<(), String> {
        repository::validate_source_branch(repo, branch)
    }

    fn integration(
        &self,
        repo: &Path,
        fork: &str,
        head: &str,
        source: &str,
    ) -> Result<Integration, String> {
        integration::integration(repo, fork, head, source)
    }

    fn merge_base(&self, repo: &Path, a: &str, b: &str) -> Option<String> {
        if !revisions::is_safe_ref(a) || !revisions::is_safe_ref(b) {
            return None;
        }
        let out = revisions::run_git(repo, &["merge-base", a, b]).ok()?;
        let sha = String::from_utf8_lossy(&out).trim().to_string();
        (!sha.is_empty()).then_some(sha)
    }

    fn current_branch(&self, repo: &Path) -> Option<String> {
        let out = revisions::run_git(repo, &["symbolic-ref", "--short", "-q", "HEAD"]).ok()?;
        let branch = String::from_utf8_lossy(&out).trim().to_string();
        (!branch.is_empty()).then_some(branch)
    }

    fn refs_containing(&self, repo: &Path, commit: &str) -> Result<Vec<String>, String> {
        retention::refs_containing(repo, commit)
    }

    fn commits_between(
        &self,
        repo: &Path,
        fork: &str,
        head: &str,
    ) -> Result<Vec<(String, String)>, String> {
        retention::commits_between(repo, fork, head)
    }

    fn uncommitted_paths(&self, worktree: &Path) -> Result<Vec<String>, String> {
        retention::uncommitted_paths(worktree)
    }
}
