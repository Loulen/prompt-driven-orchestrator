//! The skills a tree received from elsewhere: a provided Runner's copy of
//! a tree the daemon delivered into, shipped by its seed (ADR-0114 §15).

use std::path::Path;

use anyhow::Result;
use pdo_workspace::adapters::git::manifest::record_materialized_paths;
use pdo_workspace::adapters::git::repository::is_tracked;

use super::add_exclusions;

/// Exclude from git, in `worktree`, the skills delivered into it from
/// elsewhere: a provided Runner's copy of a tree the daemon delivered into
/// (ADR-0062, ADR-0114 §15). Each of `paths` (`.agents/skills/<name>`,
/// `.claude/skills/<name>`) is excluded and recorded for the delivery
/// commit's filter, as [`super::deliver`] does, when it is there, untracked (a
/// versioned homonym stays the repository's) and not behind a symlinked
/// parent (git sees the link, not what it holds).
pub fn exclude_delivered(worktree: &Path, run_id: &str, paths: &[String]) -> Result<()> {
    let mut exclusions = Vec::new();
    let mut recorded = Vec::new();
    for rel in paths {
        let path = worktree.join(rel);
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if behind_a_link(worktree, Path::new(rel)) {
            continue;
        }
        if is_tracked(worktree, rel)? {
            continue;
        }
        exclusions.push(if meta.is_dir() {
            format!("/{rel}/")
        } else {
            format!("/{rel}")
        });
        recorded.push(rel.clone());
    }
    if !exclusions.is_empty() {
        add_exclusions(worktree, run_id, &exclusions)?;
        record_materialized_paths(worktree, &recorded)?;
    }
    Ok(())
}

/// Whether a parent of `rel`, inside `worktree`, is a symlink.
fn behind_a_link(worktree: &Path, rel: &Path) -> bool {
    let mut at = worktree.to_path_buf();
    let mut parents: Vec<_> = rel.components().collect();
    parents.pop();
    parents.into_iter().any(|c| {
        at.push(c);
        std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink())
    })
}
