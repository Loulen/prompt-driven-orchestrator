//! The skills the daemon delivered into a launch's working directory, for
//! the Seed (CORE-507): their files, and the paths the Runner excludes from
//! git there.

use std::path::Path;

use crate::adapters::files;
use crate::domain::contract::{FileBlob, SeededSkills};

/// Add the files of the skills delivered into `working_dir` to `blobs`; the
/// paths the Runner excludes from git, `None` when none was delivered or
/// `working_dir` is outside `root`, the daemon's repository.
pub(super) fn collect(
    root: &Path,
    working_dir: &Path,
    blobs: &mut Vec<FileBlob>,
) -> Option<SeededSkills> {
    let mut paths = Vec::new();
    for dir in [".agents/skills", ".claude/skills"] {
        blobs.extend(files::collect(root, &working_dir.join(dir), &|_| false));
        paths.extend(delivered_in(working_dir, dir));
    }
    if paths.is_empty() {
        return None;
    }
    let worktree = working_dir.strip_prefix(root).ok()?;
    Some(SeededSkills {
        worktree: worktree.to_string_lossy().into_owned(),
        paths,
    })
}

/// The skills delivered under `dir` of `working_dir` (one entry each,
/// relative to `working_dir`): the Runner excludes them from git there, the
/// versioned ones aside. In a checkout (the mirror of the Run's worktree),
/// those its manifest records as delivered; in the mirror's plain folder of
/// a sub-worktree, everything there, which only the daemon wrote.
fn delivered_in(working_dir: &Path, dir: &str) -> Vec<String> {
    let recorded = working_dir.join(".git").exists().then(|| {
        pdo_workspace::adapters::git::manifest::materialized_paths(working_dir)
            .unwrap_or_default()
            .into_iter()
            .map(|path| String::from_utf8_lossy(&path).into_owned())
            .collect::<std::collections::BTreeSet<String>>()
    });
    let mut names: Vec<String> = std::fs::read_dir(working_dir.join(dir))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| format!("{dir}/{}", entry.file_name().to_string_lossy()))
        .filter(|path| recorded.as_ref().is_none_or(|r| r.contains(path)))
        .collect();
    names.sort();
    names
}
