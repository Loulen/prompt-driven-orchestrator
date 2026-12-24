//! Worktree probes, the Run worktree itself, and the read-only snapshots of
//! secondary repositories (ADR-0042).

use std::path::Path;

use anyhow::{Context, Result};
use tracing::info;

/// Is `dir` an existing directory inside a git working tree?
///
/// The precondition of a delivery (#654): a directory git knows nothing about has
/// nothing to deliver, and that is not the same thing as a git operation failing
/// inside a real worktree. Probed with git's own question rather than guessed from
/// an error string.
pub fn is_git_worktree(dir: &std::path::Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    std::process::Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(dir)
        .output()
        .is_ok_and(|out| {
            out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "true"
        })
}

/// Is `dir` the root of a git working tree **of its own**?
///
/// [`is_git_worktree`] answers yes for any subfolder of a repository, so a Run
/// worktree removed while a node works, then recreated by the node writing into
/// it again (`mkdir -p`), reads as a worktree whose top is the user's repository:
/// a `git add -A` there takes the user's pending changes onto the branch they
/// have checked out (CORE-642). A linked worktree, a clone or a repository answers
/// its own folder to `--show-toplevel`; a subfolder answers its enclosing one.
///
/// Also the "already a repository" probe of the scaffold (#824).
pub fn is_worktree_root(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let Ok(out) = std::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(dir)
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let top = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if top.is_empty() {
        return false;
    }
    // Both sides canonicalised: `/tmp` is a symlink to `/private/tmp` on macOS, and
    // git answers with the resolved form.
    match (std::fs::canonicalize(&top), std::fs::canonicalize(dir)) {
        (Ok(a), Ok(b)) => a == b,
        _ => top == dir.to_string_lossy(),
    }
}

/// Refuse a git write in `dir` unless it is the root of its own worktree
/// ([`is_worktree_root`]): the guard of every delivery write (CORE-642). The
/// message reaches the Run's banner through `delivery_failed`.
pub fn ensure_worktree_root(dir: &Path) -> Result<()> {
    if is_worktree_root(dir) {
        return Ok(());
    }
    anyhow::bail!(
        "{} is not the root of a git worktree (the Run's folder was removed or recreated): \
         refusing to commit there, the enclosing repository is left untouched",
        dir.display()
    )
}

pub fn worktree_has_tracked_changes(worktree_dir: &std::path::Path) -> Result<bool> {
    let output = std::process::Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(worktree_dir)
        .output()
        .context("git status failed")?;

    let status = String::from_utf8_lossy(&output.stdout);
    Ok(status.lines().any(|line| !line.starts_with("??")))
}

pub fn create_worktree(
    repo_root: &std::path::Path,
    worktree_dir: &std::path::Path,
    branch_name: &str,
    source_ref: &str,
) -> Result<()> {
    std::fs::create_dir_all(worktree_dir.parent().unwrap_or(std::path::Path::new(".")))?;

    let output = super::admin_lock::adding_a_worktree(repo_root, || {
        std::process::Command::new("git")
            .args(["worktree", "add", "-b", branch_name])
            .arg(worktree_dir)
            .arg(source_ref)
            .current_dir(repo_root)
            .output()
    })
    .context("failed to run git worktree add")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("git worktree add failed: {stderr}");
    }

    info!("Created worktree at {}", worktree_dir.display());
    Ok(())
}

/// Materialise a secondary repo's **read-only snapshot** (#465, ADR-0042).
///
/// Mirror of [`create_worktree`], with one load-bearing difference: `--detach`
/// instead of `-b <branch>`. A detached worktree has **no branch**, so:
/// - there is no ref to `branch -D` at cleanup — only a registration to `prune`;
/// - it sidesteps the #498 class (a sub-worktree branch colliding with another
///   Run's), because two Runs pinning the same secondary create two detached
///   worktrees at different paths and no shared branch name.
///
/// `sha` is the frozen commit (resolved by [`rev_parse_verified`] at Run start);
/// `dest_dir` is [`secondary_snapshot_path`]. Runs with `current_dir` set to the
/// **secondary** repo (that is the repo the worktree registers into), and shares
/// its object store — the snapshot costs no full clone.
pub fn create_secondary_snapshot(secondary_repo: &Path, dest_dir: &Path, sha: &str) -> Result<()> {
    std::fs::create_dir_all(dest_dir.parent().unwrap_or(std::path::Path::new(".")))?;

    let output = super::admin_lock::adding_a_worktree(secondary_repo, || {
        std::process::Command::new("git")
            .args(["worktree", "add", "--detach"])
            .arg(dest_dir)
            .arg(sha)
            .current_dir(secondary_repo)
            .output()
    })
    .context("failed to run git worktree add --detach for a secondary snapshot")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("git worktree add --detach (secondary) failed: {stderr}");
    }

    info!(
        "Created secondary snapshot at {} (detached @ {sha}) from {}",
        dest_dir.display(),
        secondary_repo.display()
    );
    Ok(())
}

/// Tear down one secondary snapshot at cleanup (#465, ADR-0042).
///
/// Best-effort like [`reap_orphan_sub_worktree`] and `cleanup_run` — a missing
/// snapshot / secondary is fine — but the **`prune` is never skipped**: the
/// worktree registration lives in the *secondary* repo's `.git`, OUTSIDE
/// `repo_root`, so the Run's `remove_dir_all(<run_dir>)` cannot clear it. Without
/// the prune, every multi-repo Run leaves a dangling `--detach` registration in
/// the secondary (the #498 class), and a future `worktree add` at the same path
/// fails 255.
///
/// `current_dir` is the **secondary** repo, since that is where the registration
/// and `prune` operate.
pub fn remove_secondary_snapshot(secondary_repo: &Path, snapshot_dir: &Path) {
    let _ = std::process::Command::new("git")
        .args(["worktree", "remove", "--force"])
        .arg(snapshot_dir)
        .current_dir(secondary_repo)
        .output();
    // The prune is the part `cleanup_run` cannot do from the primary: it clears the
    // dangling registration in the secondary's .git even if the dir is already gone.
    let _ = std::process::Command::new("git")
        .args(["worktree", "prune"])
        .current_dir(secondary_repo)
        .output();
    if snapshot_dir.exists() {
        let _ = std::fs::remove_dir_all(snapshot_dir);
    }
    info!(
        "Reaped secondary snapshot {} from {} (worktree remove + prune, #465/#498)",
        snapshot_dir.display(),
        secondary_repo.display()
    );
}
