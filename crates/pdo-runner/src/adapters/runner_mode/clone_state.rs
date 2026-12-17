//! The state of a Run's clone (revision 8): what its worktrees hold that the
//! Run's remote does not, the daemon asking before an archive deletes the
//! clone (the **Travail retenu**). Disk-driven, as the tidy that removes it:
//! a Runner restarted since still tells it.

use std::path::{Path, PathBuf};

use pdo_workspace::adapters::git::retention::{uncommitted_paths, unpushed_commits};
use pdo_workspace::domain::worktree_layout::default_run_dir;

use super::RunnerSide;
use crate::domain::contract::{CloneCommit, CloneState};

/// The most files an answer names: past it, only their count, so the answer
/// always fits in a frame (an agent may leave thousands of files).
pub(super) const MAX_CLONE_FILES: usize = 500;

impl RunnerSide {
    /// What `run_id`'s clone holds that its remote does not, `pushed` the
    /// commits the daemon knows were pushed. Empty when the Runner holds no
    /// clone of it; unreadable when `run_id` cannot name one (a path).
    pub(super) fn clone_state(&self, run_id: &str, pushed: &[String]) -> CloneState {
        match self.clone_of(run_id) {
            Some(root) => clone_state_of(&default_run_dir(&root, run_id), pushed),
            None => CloneState {
                unreadable: Some(format!("`{run_id}` names no Run")),
                ..CloneState::default()
            },
        }
    }
}

/// What the worktrees of the run dir `run_dir` hold that the remote does
/// not: its worktree, its isolated nodes' sub-worktrees, its secondary
/// repositories. Each path is shown from the run dir.
pub(super) fn clone_state_of(run_dir: &Path, pushed: &[String]) -> CloneState {
    let mut state = CloneState::default();
    for (dir, prefix) in worktrees(run_dir) {
        match unpushed_commits(&dir, pushed) {
            Ok(commits) => {
                for (sha, subject) in commits {
                    if !state.commits.iter().any(|c| c.sha == sha) {
                        state.commits.push(CloneCommit { sha, subject });
                    }
                }
            }
            Err(why) => {
                state
                    .unreadable
                    .get_or_insert(format!("commits of {prefix} unreadable: {}", why.trim()));
            }
        }
        match uncommitted_paths(&dir) {
            Ok(files) => state
                .files
                .extend(files.into_iter().map(|f| format!("{prefix}{f}"))),
            Err(why) => {
                state
                    .unreadable
                    .get_or_insert(format!("files of {prefix} unreadable: {}", why.trim()));
            }
        }
    }
    if state.files.len() > MAX_CLONE_FILES {
        state.more_files = state.files.len() - MAX_CLONE_FILES;
        state.files.truncate(MAX_CLONE_FILES);
    }
    state
}

/// The worktrees of a run dir still on disk, with their path from it: a
/// folder with its own `.git` only (git asked anywhere else would read the
/// repository around it).
fn worktrees(run_dir: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    let worktree = run_dir.join("worktree");
    if worktree.join(".git").exists() {
        found.push((worktree, "worktree/".to_string()));
    }
    for top in ["nodes", "repos"] {
        let mut dirs = Vec::new();
        for entry in children(&run_dir.join(top)) {
            if top == "repos" {
                dirs.push(entry);
            } else {
                dirs.extend(children(&entry));
            }
        }
        for dir in dirs {
            if dir.join(".git").exists() {
                let rel = dir.strip_prefix(run_dir).unwrap_or(&dir);
                found.push((dir.clone(), format!("{}/", rel.display())));
            }
        }
    }
    found.sort();
    found
}

fn children(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// An origin with one commit, cloned as a Run's worktree under a run
    /// dir: the origin and the run dir.
    fn cloned_run() -> (tempfile::TempDir, tempfile::TempDir) {
        let origin = tempfile::tempdir().unwrap();
        git(origin.path(), &["init", "-q", "-b", "main"]);
        std::fs::write(origin.path().join("README.md"), "# r\n").unwrap();
        git(origin.path(), &["add", "."]);
        git(
            origin.path(),
            &[
                "-c",
                "user.email=t@t",
                "-c",
                "user.name=T",
                "commit",
                "-qm",
                "init",
            ],
        );
        let run = tempfile::tempdir().unwrap();
        let url = origin.path().to_string_lossy().to_string();
        git(run.path(), &["clone", "-q", &url, "worktree"]);
        (origin, run)
    }

    #[test]
    fn a_clean_clone_holds_nothing() {
        let (_origin, run) = cloned_run();
        assert!(clone_state_of(run.path(), &[]).is_clean());
    }

    #[test]
    fn its_uncommitted_files_and_unpushed_commits_are_named_from_the_run_dir() {
        let (_origin, run) = cloned_run();
        let wt = run.path().join("worktree");
        std::fs::write(wt.join("done.txt"), "work").unwrap();
        git(&wt, &["add", "done.txt"]);
        git(
            &wt,
            &[
                "-c",
                "user.email=t@t",
                "-c",
                "user.name=T",
                "commit",
                "-qm",
                "never pushed",
            ],
        );
        std::fs::write(wt.join("notes.txt"), "left").unwrap();
        std::fs::create_dir_all(wt.join(".pdo/artifacts")).unwrap();
        std::fs::write(wt.join(".pdo/artifacts/out.md"), "plumbing").unwrap();
        let state = clone_state_of(run.path(), &[]);
        assert_eq!(state.files, vec!["worktree/notes.txt"]);
        assert_eq!(state.commits.len(), 1);
        assert_eq!(state.commits[0].subject, "never pushed");
        assert_eq!(state.unreadable, None);
        // Pushed by URL: the daemon says so, the commit is held.
        let head = git(&wt, &["rev-parse", "HEAD"]);
        assert!(clone_state_of(run.path(), &[head]).commits.is_empty());
    }

    #[test]
    fn past_the_most_files_an_answer_names_only_their_count() {
        let (_origin, run) = cloned_run();
        let wt = run.path().join("worktree");
        for i in 0..MAX_CLONE_FILES + 3 {
            std::fs::write(wt.join(format!("f{i}.txt")), "x").unwrap();
        }
        let state = clone_state_of(run.path(), &[]);
        assert_eq!(state.files.len(), MAX_CLONE_FILES);
        assert_eq!(state.more_files, 3);
    }

    #[test]
    fn a_worktree_git_cannot_read_is_unreadable_never_clean() {
        let run = tempfile::tempdir().unwrap();
        let broken = run.path().join("worktree");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join(".git"), "gitdir: /nowhere\n").unwrap();
        let state = clone_state_of(run.path(), &[]);
        assert!(state.unreadable.is_some(), "{state:?}");
    }

    #[test]
    fn a_run_without_clone_holds_nothing() {
        let run = tempfile::tempdir().unwrap();
        assert!(clone_state_of(&run.path().join("gone"), &[]).is_clean());
    }
}
