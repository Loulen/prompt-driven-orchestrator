//! Serving one clone from a Dépôt de référence: the access check, the
//! update or the creation of the Dépôt de référence, the local clone.

use std::fs::{File, OpenOptions};
use std::path::Path;
use std::time::Instant;

use anyhow::Context;
use tracing::{info, warn};

use super::{redact, Served, LAST_USED};
use crate::adapters::files;

/// The access check: `git ls-remote` of `url` with the Run's credentials.
/// The branch its `HEAD` names, when it says.
fn check_access(url: &str, env: &[(String, String)]) -> anyhow::Result<Option<String>> {
    let cwd = std::env::temp_dir();
    let out = git_naming(&cwd, &["ls-remote", "--symref", url, "HEAD"], env, url)
        .with_context(|| format!("check the access to {}", redact(url)))?;
    Ok(out.lines().find_map(|line| {
        line.strip_prefix("ref: ")
            .and_then(|rest| rest.split_whitespace().next())
            .map(str::to_string)
    }))
}

/// Under the lock of `repo`: check the access, create or update the Dépôt
/// de référence (from nothing when `recreate`), clone it at `dest`. One that
/// fails and is damaged is made again once; one that fails sound (the
/// network, the `origin`) is kept.
pub(super) fn serve_locked(
    repo: &Path,
    lock_path: &Path,
    url: &str,
    dest: &Path,
    env: &[(String, String)],
    recreate: bool,
) -> anyhow::Result<Served> {
    let lock = open_lock(lock_path)?;
    lock.lock()
        .with_context(|| format!("lock {}", lock_path.display()))?;
    let head = check_access(url, env)?;
    if recreate {
        let _ = std::fs::remove_dir_all(repo);
    }
    let existed = repo.exists();
    let served = match fill_and_clone(repo, url, dest, env, head.as_deref()) {
        Ok(()) if existed => Served::Fetched,
        Ok(()) if recreate => Served::Recreated,
        Ok(()) => Served::Created,
        Err(e) if existed && !sound(repo) => {
            warn!(
                "the reference repository {} is damaged ({e:#}): made again",
                repo.display()
            );
            discard(repo, dest);
            if let Err(e) = fill_and_clone(repo, url, dest, env, head.as_deref()) {
                discard(repo, dest);
                return Err(e);
            }
            Served::Recreated
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(dest);
            if !existed {
                let _ = std::fs::remove_dir_all(repo);
            }
            return Err(e);
        }
    };
    let _ = std::fs::write(repo.join(LAST_USED), b"");
    Ok(served)
}

/// Whether the repository at `dir` is whole: every object its refs reach is
/// there.
pub(super) fn sound(dir: &Path) -> bool {
    files::git(dir, &["fsck", "--connectivity-only", "--no-progress"], &[]).is_ok()
}

/// `git` naming `url` in its arguments, its failure saying `url` without its
/// credentials.
fn git_naming(
    dir: &Path,
    args: &[&str],
    env: &[(String, String)],
    url: &str,
) -> anyhow::Result<String> {
    files::git(dir, args, env)
        .map_err(|e| anyhow::anyhow!("{}", format!("{e:#}").replace(url, &redact(url))))
}

/// Create or update the Dépôt de référence `repo` from `url`, then clone it
/// at `dest`.
fn fill_and_clone(
    repo: &Path,
    url: &str,
    dest: &Path,
    env: &[(String, String)],
    head: Option<&str>,
) -> anyhow::Result<()> {
    let started = Instant::now();
    if !repo.exists() {
        std::fs::create_dir_all(repo)?;
        files::git(repo, &["init", "--bare", "--quiet"], &[])?;
        // A gc after a fetch runs before the clone, not behind it.
        files::git(repo, &["config", "gc.autoDetach", "false"], &[])?;
    }
    git_naming(
        repo,
        &[
            "fetch",
            "--quiet",
            "--prune",
            "--no-write-fetch-head",
            url,
            "+refs/heads/*:refs/heads/*",
            "+refs/tags/*:refs/tags/*",
        ],
        env,
        url,
    )
    .with_context(|| format!("fetch {} into its reference repository", redact(url)))?;
    if let Some(head) = head {
        let _ = files::git(repo, &["symbolic-ref", "HEAD", head], &[]);
    }
    let fetched = started.elapsed();
    let parent = dest
        .parent()
        .ok_or_else(|| anyhow::anyhow!("{} has no parent", dest.display()))?;
    std::fs::create_dir_all(parent)?;
    files::git(
        parent,
        &[
            "clone",
            "--quiet",
            "--no-checkout",
            &repo.to_string_lossy(),
            &dest.to_string_lossy(),
        ],
        &[],
    )
    .context("clone from the reference repository")?;
    git_naming(dest, &["remote", "set-url", "origin", url], &[], url)?;
    info!(
        "{} served from its reference repository: fetched in {:.2} s, cloned in {:.2} s",
        redact(url),
        fetched.as_secs_f64(),
        (started.elapsed() - fetched).as_secs_f64()
    );
    Ok(())
}

/// Remove a damaged Dépôt de référence and what was cloned from it.
fn discard(repo: &Path, dest: &Path) {
    let _ = std::fs::remove_dir_all(repo);
    let _ = std::fs::remove_dir_all(dest);
}

pub(super) fn open_lock(path: &Path) -> anyhow::Result<File> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .with_context(|| format!("open {}", path.display()))
}
