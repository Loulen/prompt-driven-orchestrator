//! Where the Runner puts a Run: its clone, and the secondary repositories it
//! reads.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context};
use tracing::info;

use crate::adapters::files;
use crate::domain::contract::PrepareRun;

/// Clone the Run under `root`: the branch the daemon pushed, checked out as
/// the Run's worktree at the same place relative to the clone as the daemon's
/// is to its repository. An existing clone (a relaunch on the same Runner) is
/// moved to the pushed branch instead, and reset to the commit the daemon
/// names ([`PrepareRun::reset_to`]): what it committed but never pushed, and
/// the untracked files it left, are dropped. Where the Run is cloned.
pub(super) fn clone_run(root: &Path, prepare: &PrepareRun) -> anyhow::Result<PathBuf> {
    let workspace_root = root.join(&prepare.run_id);
    let worktree = pdo_workspace::domain::worktree_layout::worktree_dir_for_run(
        &workspace_root,
        &prepare.run_id,
    );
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
        if let Err(e) = fresh_clone(root, &workspace_root, &worktree, prepare) {
            let _ = std::fs::remove_dir_all(&workspace_root);
            return Err(e);
        }
    }
    Ok(workspace_root)
}

/// A first clone of the Run under `workspace_root`, its branch checked out at
/// `worktree`.
fn fresh_clone(
    root: &Path,
    workspace_root: &Path,
    worktree: &Path,
    prepare: &PrepareRun,
) -> anyhow::Result<()> {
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
    files::git(
        workspace_root,
        &[
            "branch",
            "--quiet",
            &prepare.branch,
            &format!("origin/{}", prepare.branch),
        ],
        &[],
    )?;
    files::git(
        workspace_root,
        &[
            "worktree",
            "add",
            "--quiet",
            &worktree.to_string_lossy(),
            &prepare.branch,
        ],
        &[],
    )
    .context("check the Run's branch out")?;
    Ok(())
}

/// A secondary repository, cloned and detached at its pin.
pub(super) fn clone_secondary(
    url: &str,
    dest: &Path,
    sha: &str,
    env: &[(String, String)],
) -> anyhow::Result<()> {
    if !dest.join(".git").exists() {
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
        .with_context(|| format!("clone the secondary repository {url}"))?;
    }
    files::git(dest, &["checkout", "--quiet", "--detach", sha], &[])
        .with_context(|| format!("check {sha} out in {}", dest.display()))?;
    Ok(())
}
