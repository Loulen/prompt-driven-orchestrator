//! Where the Runner puts a Run: its clone, and the secondary repositories it
//! reads. Each is cloned through its Dépôt de référence ([`super::reference`])
//! when the Runner keeps them, straight from its `origin` otherwise.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context};
use tracing::info;

use super::reference::{redact, ReferenceStore, Served};
use crate::adapters::files;
use crate::domain::contract::PrepareRun;

/// Clone the Run under `root`: the branch the daemon pushed, checked out as
/// the Run's worktree at the same place relative to the clone as the daemon's
/// is to its repository. An existing clone (a relaunch on the same Runner) is
/// moved to the pushed branch instead, and reset to the commit the daemon
/// names ([`PrepareRun::reset_to`]): what it committed but never pushed, and
/// the untracked files it left, are dropped. Where the Run is cloned, and
/// what its first clone did with the Dépôt de référence (`None`: no first
/// clone, or no Dépôt de référence).
pub(super) fn clone_run(
    root: &Path,
    references: &ReferenceStore,
    prepare: &PrepareRun,
) -> anyhow::Result<(PathBuf, Option<Served>)> {
    let workspace_root = root.join(&prepare.run_id);
    let worktree = pdo_workspace::domain::worktree_layout::worktree_dir_for_run(
        &workspace_root,
        &prepare.run_id,
    );
    let mut served = None;
    if worktree.join(".git").exists() {
        files::follow_branch(
            &worktree,
            &prepare.clone_url,
            &prepare.branch,
            &prepare.git_env,
        )?;
        if let Some(head) = &prepare.reset_to {
            files::git(&worktree, &["reset", "--hard", "--quiet", head], &[])
                .context("reset the Run's clone to the last pushed commit")?;
            // What the node left untracked goes too; `.pdo` (its artifacts)
            // and what the repository ignores stay.
            files::git(&worktree, &["clean", "-fdq", "-e", ".pdo"], &[])
                .context("clean the Run's clone")?;
            info!(
                "run {}: its clone reset to {head}, the last pushed commit",
                prepare.run_id
            );
        }
    } else {
        let _ = std::fs::remove_dir_all(&workspace_root);
        // A clone that fails leaves nothing behind: the Run does not exist
        // (CORE-405).
        match fresh_clone(root, references, &workspace_root, &worktree, prepare) {
            Ok(s) => served = s,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&workspace_root);
                return Err(e);
            }
        }
    }
    Ok((workspace_root, served))
}

/// A first clone of the Run under `workspace_root`, its branch checked out at
/// `worktree`: through the Dépôt de référence of its `origin` when the
/// Runner keeps them.
fn fresh_clone(
    root: &Path,
    references: &ReferenceStore,
    workspace_root: &Path,
    worktree: &Path,
    prepare: &PrepareRun,
) -> anyhow::Result<Option<Served>> {
    let check_out = |clone: &Path| check_out_branch(clone, worktree, &prepare.branch);
    if references.enabled() {
        return references
            .clone_through(
                &prepare.clone_url,
                workspace_root,
                &prepare.git_env,
                &check_out,
            )
            .context("clone the Run's repository")
            .map(Some);
    }
    files::git(
        root,
        &[
            "clone",
            "--quiet",
            "--no-checkout",
            &prepare.clone_url,
            &workspace_root.to_string_lossy(),
        ],
        &prepare.git_env,
    )
    .context("clone the Run's repository")?;
    check_out(workspace_root)?;
    Ok(None)
}

/// The Run's branch, from the clone's `origin`, checked out at `worktree`.
fn check_out_branch(clone: &Path, worktree: &Path, branch: &str) -> anyhow::Result<()> {
    files::git(
        clone,
        &["branch", "--quiet", branch, &format!("origin/{branch}")],
        &[],
    )?;
    files::git(
        clone,
        &[
            "worktree",
            "add",
            "--quiet",
            &worktree.to_string_lossy(),
            branch,
        ],
        &[],
    )
    .context("check the Run's branch out")?;
    Ok(())
}

/// A secondary repository, cloned (through its Dépôt de référence when the
/// Runner keeps them) and detached at its pin.
pub(super) fn clone_secondary(
    references: &ReferenceStore,
    url: &str,
    dest: &Path,
    sha: &str,
    env: &[(String, String)],
) -> anyhow::Result<()> {
    let detach = |clone: &Path| {
        files::git(clone, &["checkout", "--quiet", "--detach", sha], &[])
            .map(|_| ())
            .with_context(|| format!("check {sha} out in {}", clone.display()))
    };
    if dest.join(".git").exists() {
        return detach(dest);
    }
    if references.enabled() {
        let served = references
            .clone_through(url, dest, env, &detach)
            .with_context(|| format!("clone the secondary repository {}", redact(url)))?;
        info!(
            "{}: cloned, its reference repository {}",
            dest.display(),
            served.as_str()
        );
        return Ok(());
    }
    let parent = dest
        .parent()
        .ok_or_else(|| anyhow!("{} has no parent", dest.display()))?;
    std::fs::create_dir_all(parent)?;
    files::git(
        parent,
        &[
            "clone",
            "--quiet",
            "--no-checkout",
            url,
            &dest.to_string_lossy(),
        ],
        env,
    )
    .with_context(|| format!("clone the secondary repository {}", redact(url)))?;
    detach(dest)
}
