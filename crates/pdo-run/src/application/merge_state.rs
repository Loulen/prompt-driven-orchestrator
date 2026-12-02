//! The **État de fusion** of a Run (CONTEXT.md), read in git at each call and
//! stored nowhere (ADR-0012: a read, no action): for each repository where
//! the Run has commits, whether its source branch holds them and since when.
//! Served to the extensions by `Host::run_merge_state`.

use std::path::{Path, PathBuf};

use pdo_workspace::adapters::git::integration::integration;
use pdo_workspace::adapters::git::revisions::{rev_parse, run_git};
use pdo_workspace::domain::integration::Integration;
use pdo_workspace::domain::worktree_layout::secondary_snapshot_in;

use crate::application::paths::{effective_repo_root, run_dir};
use crate::domain::merge_state::{merge_subjects, LiveHead, MergeSubject};
use crate::domain::projection::project;
use crate::domain::state::RunStatus;
use crate::Runs;

/// The État de fusion of a Run, before the extension API carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunMerge {
    /// Archived: its worktree and branch cleaned (« rangé »).
    pub archived: bool,
    /// The repositories where the Run has commits, or where git cannot tell.
    pub repos: Vec<RepoMerge>,
}

/// The Fusion of a Run in one repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoMerge {
    pub repo: String,
    /// The branch the work is read against.
    pub source_branch: String,
    /// What git answers; `Err` says why it cannot tell. Never
    /// [`Integration::NoCommits`]: such a repository is left out.
    pub integration: Result<Integration, String>,
}

impl Runs {
    /// The État de fusion of `run_id`; `None` for a Run the daemon does not
    /// know (or forgot). Costly (git): from a route or a task.
    pub async fn run_merge_state(&self, run_id: &str) -> Option<RunMerge> {
        let events = self.store().events(run_id).await.ok()?;
        let run = project(&events)?;
        let primary = effective_repo_root(self, &run);
        // Its snapshots are in the run dir it froze (the Racine des Runs; a
        // Run on a provided Runner keeps it in its repository, by its mirror).
        let run_dir = run_dir(self, &run);
        let subjects = merge_subjects(&run, &events, &primary.to_string_lossy());
        let archived = run.status == RunStatus::Archived;
        let repos = tokio::task::spawn_blocking(move || {
            subjects
                .into_iter()
                .filter_map(|subject| repo_merge(&run_dir, archived, subject))
                .collect()
        })
        .await
        .ok()?;
        Some(RunMerge { archived, repos })
    }
}

/// The Fusion in `subject`'s repository; `None` when the Run has no commit
/// there.
fn repo_merge(
    run_dir: &Path,
    archived: bool,
    subject: MergeSubject,
) -> Option<RepoMerge> {
    let repo = PathBuf::from(&subject.repo);
    let source_branch = subject
        .source_branch
        .clone()
        .unwrap_or_else(|| current_branch(&repo));
    let read = || -> Result<Integration, String> {
        let head = head_of(run_dir, &repo, archived, &subject)?;
        let fork = match &subject.fork {
            Some(fork) => fork.clone(),
            // A Run older than its frozen fork point: where its work left
            // the source.
            None => String::from_utf8_lossy(
                &run_git(&repo, &["merge-base", &head, &source_branch])
                    .map_err(|_| "the Run's fork point is unknown".to_string())?,
            )
            .trim()
            .to_string(),
        };
        integration(&repo, &fork, &head, &source_branch)
    };
    let integration = read();
    (integration != Ok(Integration::NoCommits)).then_some(RepoMerge {
        repo: subject.repo,
        source_branch,
        integration,
    })
}

/// The Run's head in `repo`: its branch or snapshot while they exist, else
/// the last head the log knows. In the primary, nothing delivered means no
/// commit: its fork point. A secondary's commits leave no trace in the log
/// (PDO delivers the primary only): without its snapshot or a head kept at
/// the archive, its head is unknown, never « no commit ».
fn head_of(
    run_dir: &Path,
    repo: &Path,
    archived: bool,
    subject: &MergeSubject,
) -> Result<String, String> {
    let live = if archived || !repo.is_dir() {
        None
    } else {
        match &subject.live {
            LiveHead::Branch(branch) => rev_parse(repo, &format!("refs/heads/{branch}")),
            LiveHead::Snapshot(alias) => {
                let snapshot = secondary_snapshot_in(run_dir, alias);
                snapshot
                    .is_dir()
                    .then(|| rev_parse(&snapshot, "HEAD"))
                    .flatten()
            }
        }
    };
    let fork = match subject.live {
        LiveHead::Branch(_) => subject.fork.clone(),
        LiveHead::Snapshot(_) => None,
    };
    live.or_else(|| subject.last_known_head.clone())
        .or(fork)
        .ok_or_else(|| "the Run's head is unknown".to_string())
}

/// The branch `repo` has checked out, for a Run that named no source branch;
/// `HEAD` when it is detached or unreadable.
fn current_branch(repo: &Path) -> String {
    run_git(repo, &["symbolic-ref", "--short", "-q", "HEAD"])
        .ok()
        .map(|out| String::from_utf8_lossy(&out).trim().to_string())
        .filter(|branch| !branch.is_empty())
        .unwrap_or_else(|| "HEAD".to_string())
}
