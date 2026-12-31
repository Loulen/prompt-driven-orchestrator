//! The git moves of a cloned workspace across the link (CORE-388): push,
//! fetch, fast-forward, and the `git` call they share.

use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context};
use pdo_kernel::extension_host::GitAddress;
use pdo_workspace::adapters::git::addresses::remote_address;
use tracing::warn;

/// `git -C dir <args>` with `env` added, its stdout trimmed, or its stderr,
/// in English: the daemon reads a refusal in it.
pub fn git(dir: &Path, args: &[&str], env: &[(String, String)]) -> anyhow::Result<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .output()
        .with_context(|| format!("run git {}", args.join(" ")))?;
    if !out.status.success() {
        bail!(
            "git {} failed in {}: {}",
            args.join(" "),
            dir.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The address `repo` pushes to: its `origin`'s.
pub fn push_address(repo: &Path) -> Option<GitAddress> {
    remote_address(repo, "origin", true)
}

/// Where a secondary repository is cloned from on the other end: its
/// `origin` when `sha` is known to be there, its own path otherwise (a Runner
/// on the same machine).
pub fn secondary_address(repo: &Path, sha: &str) -> GitAddress {
    if let Some(address) = push_address(repo) {
        let on_origin = git(repo, &["branch", "-r", "--contains", sha], &[])
            .map(|out| out.lines().any(|l| l.trim().starts_with("origin/")))
            .unwrap_or(false);
        if on_origin {
            return address;
        }
    }
    GitAddress::new(repo.to_string_lossy())
}

/// Push `branch` of `worktree` to `url`.
pub fn push_branch(
    worktree: &Path,
    url: &str,
    branch: &str,
    env: &[(String, String)],
) -> anyhow::Result<()> {
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
    git(worktree, &["push", "--quiet", url, &refspec], env).map(|_| ())
}

/// Delete `branch` from `url`, pushing from `repo`.
pub fn delete_remote_branch(
    repo: &Path,
    url: &str,
    branch: &str,
    env: &[(String, String)],
) -> anyhow::Result<()> {
    let refspec = format!(":refs/heads/{branch}");
    git(repo, &["push", "--quiet", url, &refspec], env).map(|_| ())
}

/// Fetch `branch` from `url` and move `worktree` to it: a fast-forward, or
/// a hard reset when the two diverged (the Runner's branch is authoritative).
/// The commit the worktree is at.
pub fn follow_branch(
    worktree: &Path,
    url: &str,
    branch: &str,
    env: &[(String, String)],
) -> anyhow::Result<String> {
    git(
        worktree,
        &["fetch", "--quiet", url, &format!("refs/heads/{branch}")],
        env,
    )?;
    let fetched = git(worktree, &["rev-parse", "FETCH_HEAD"], &[])?;
    if git(worktree, &["merge", "--ff-only", "--quiet", &fetched], &[]).is_err() {
        warn!(
            "{} diverged from {url} {branch}: reset to the Runner's {fetched}",
            worktree.display()
        );
        git(worktree, &["reset", "--hard", "--quiet", &fetched], &[])?;
    }
    Ok(fetched)
}

/// Fetch `branch` from `url` into the local branch of the same name of
/// `repo` (not checked out there).
pub fn fetch_branch(
    repo: &Path,
    url: &str,
    branch: &str,
    env: &[(String, String)],
) -> anyhow::Result<()> {
    let refspec = format!("+refs/heads/{branch}:refs/heads/{branch}");
    git(repo, &["fetch", "--quiet", url, &refspec], env).map(|_| ())
}
