//! The seed of a launch on the Runner: the files the daemon wrote, and the
//! skills among them excluded from git in the worktree they are delivered
//! into (ADR-0062), as the daemon excludes them in its own.

use std::path::{Path, PathBuf};

use pdo_workspace::adapters::git::repository::is_tracked;

use crate::adapters::files;
use crate::domain::contract::{FileBlob, SeededSkills};

/// Write `blobs` under `root` (the Run's clone), then exclude the delivered
/// `skills` from git in their worktree: no delivery commit and no Point de
/// reprise carries them. A skill the worktree versions under the same name
/// stays the repository's: none of its files is written. Answers how many
/// files were written.
pub(super) fn seed(
    root: &Path,
    run_id: &str,
    blobs: &[FileBlob],
    skills: Option<&SeededSkills>,
) -> anyhow::Result<usize> {
    let Some(skills) = skills else {
        return files::write_all(root, blobs);
    };
    let tree_rel = files::safe_relative(&skills.worktree)?;
    let tree = root.join(&tree_rel);
    for path in &skills.paths {
        files::safe_relative(path)?;
        let well_formed = !skill_name(path).is_empty()
            && [".agents/skills/", ".claude/skills/"]
                .iter()
                .any(|dir| path.strip_prefix(dir).is_some_and(|n| !n.contains('/')))
            && !path.contains(['\n', '\r']);
        anyhow::ensure!(well_formed, "`{path}` names no delivered skill");
    }
    let in_git = tree.join(".git").exists();
    // A name either location versions is the repository's, both locations
    // left alone, as the daemon's delivery does.
    let mut versioned: Vec<&str> = Vec::new();
    if in_git {
        for path in &skills.paths {
            if is_tracked(&tree, path)? {
                versioned.push(skill_name(path));
            }
        }
    }
    let delivered: Vec<String> = skills
        .paths
        .iter()
        .filter(|path| !versioned.contains(&skill_name(path)))
        .cloned()
        .collect();
    let left_out: Vec<PathBuf> = skills
        .paths
        .iter()
        .filter(|path| versioned.contains(&skill_name(path)))
        .map(|path| tree_rel.join(path))
        .collect();
    let kept: Vec<FileBlob> = blobs
        .iter()
        .filter(|blob| {
            !left_out
                .iter()
                .any(|v| Path::new(&blob.path).starts_with(v))
        })
        .cloned()
        .collect();
    let written = files::write_all(root, &kept)?;
    if in_git {
        pdo_skill::adapters::delivery::exclude_delivered(&tree, run_id, &delivered)?;
    }
    Ok(written)
}

/// The skill a delivered path is of: its last component.
fn skill_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[cfg(test)]
mod tests;
