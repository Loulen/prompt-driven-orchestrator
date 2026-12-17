//! The **Travail retenu** of a Run (CONTEXT.md, ADR
//! draft-archiver-verifie-que-le-travail-est-retenu): whether archiving it
//! loses nothing. Pure: git answers the facts (`application::archive`), this
//! module names what would be lost and the refusal that says it.

use serde::Serialize;
use serde_json::{json, Value};

/// The wire `error` of the archive refused for want of a retained work.
pub const WORK_NOT_RETAINED: &str = "work_not_retained";

/// Why a repository's work is not retained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LossReason {
    /// git could not tell: never deleted unchecked.
    Unreadable,
    /// Commits only the Run's own branches (or none) hold, its source
    /// without them.
    NotIntegrated,
    /// Files its worktree has not committed.
    Uncommitted,
}

/// A commit only the Run holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LostCommit {
    pub sha: String,
    pub subject: String,
}

/// What archiving would lose in one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoLoss {
    pub repo: String,
    pub reason: LossReason,
    pub commits: Vec<LostCommit>,
    pub files: Vec<String>,
    /// Why git could not tell, for [`LossReason::Unreadable`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// What archiving would lose of one Run, by repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunLoss {
    pub run_id: String,
    pub repos: Vec<RepoLoss>,
}

/// What git says of a Run's line of work in one repository.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepoFacts {
    pub repo: String,
    /// The commits since the fork point only the Run's branches hold and its
    /// source does not: empty when it has none, when another branch holds
    /// its head, or when its source integrated them.
    pub commits: Vec<LostCommit>,
    /// The paths its worktree has not committed.
    pub files: Vec<String>,
    /// Why git could not tell, at any step.
    pub unreadable: Option<String>,
}

/// What archiving loses in a repository, `None` when its work is retained.
/// Unreadable first (never deleted unchecked), then the commits, then the
/// files: the commits and files are always all listed.
pub fn repo_loss(facts: RepoFacts) -> Option<RepoLoss> {
    let reason = match (
        &facts.unreadable,
        facts.commits.is_empty(),
        facts.files.is_empty(),
    ) {
        (Some(_), _, _) => LossReason::Unreadable,
        (None, false, _) => LossReason::NotIntegrated,
        (None, true, false) => LossReason::Uncommitted,
        (None, true, true) => return None,
    };
    Some(RepoLoss {
        repo: facts.repo,
        reason,
        commits: facts.commits,
        files: facts.files,
        detail: facts.unreadable,
    })
}

/// Whether the full ref `refname` is a branch the archive of the Runs
/// `archived` deletes: their local `pdo/run-<id>` and `pdo/sub-<id>-…`. Such
/// a branch never makes a work retained; a remote-tracking copy does.
pub fn is_archived_branch(refname: &str, archived: &[&str]) -> bool {
    let Some(branch) = refname.strip_prefix("refs/heads/") else {
        return false;
    };
    archived.iter().any(|id| {
        branch == format!("pdo/run-{id}") || branch.starts_with(&format!("pdo/sub-{id}-"))
    })
}

/// The body of a refused archive (`409`), and of its dry run (`200`, with
/// `dry_run` and `retained`).
pub fn refusal_body(losses: &[RunLoss]) -> Value {
    let repos: usize = losses.iter().map(|run| run.repos.len()).sum();
    json!({
        "error": WORK_NOT_RETAINED,
        "message": format!(
            "{} run(s) hold work archiving would lose in {repos} repository(ies); \
             archive with force to lose it",
            losses.len()
        ),
        "runs": losses,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> RepoFacts {
        RepoFacts {
            repo: "/repo".into(),
            ..RepoFacts::default()
        }
    }

    fn commit() -> LostCommit {
        LostCommit {
            sha: "abc".into(),
            subject: "work".into(),
        }
    }

    #[test]
    fn a_repository_without_lost_commit_nor_file_is_retained() {
        assert_eq!(repo_loss(facts()), None);
    }

    #[test]
    fn the_unreadable_wins_and_the_commits_and_files_are_all_kept() {
        let loss = repo_loss(RepoFacts {
            commits: vec![commit()],
            files: vec!["a.txt".into()],
            unreadable: Some("fork point unknown".into()),
            ..facts()
        })
        .unwrap();
        assert_eq!(loss.reason, LossReason::Unreadable);
        assert_eq!(loss.detail.as_deref(), Some("fork point unknown"));
        assert_eq!((loss.commits.len(), loss.files.len()), (1, 1));
    }

    #[test]
    fn the_commits_come_before_the_files() {
        let with_both = RepoFacts {
            commits: vec![commit()],
            files: vec!["a.txt".into()],
            ..facts()
        };
        assert_eq!(
            repo_loss(with_both).unwrap().reason,
            LossReason::NotIntegrated
        );
        let files_only = RepoFacts {
            files: vec!["a.txt".into()],
            ..facts()
        };
        assert_eq!(
            repo_loss(files_only).unwrap().reason,
            LossReason::Uncommitted
        );
    }

    #[test]
    fn only_the_local_branches_of_the_archived_runs_are_theirs() {
        let archived = ["r1", "r2"];
        assert!(is_archived_branch("refs/heads/pdo/run-r1", &archived));
        assert!(is_archived_branch("refs/heads/pdo/run-r2", &archived));
        assert!(is_archived_branch(
            "refs/heads/pdo/sub-r1-impl-iter-1",
            &archived
        ));
        assert!(!is_archived_branch("refs/heads/pdo/run-r10", &archived));
        assert!(!is_archived_branch("refs/heads/pdo/run-r3", &archived));
        assert!(!is_archived_branch("refs/heads/integration/x", &archived));
        assert!(!is_archived_branch(
            "refs/remotes/origin/pdo/run-r1",
            &archived
        ));
    }

    #[test]
    fn the_refusal_lists_each_run_its_repositories_commits_and_files() {
        let body = refusal_body(&[RunLoss {
            run_id: "r1".into(),
            repos: vec![repo_loss(RepoFacts {
                commits: vec![commit()],
                ..facts()
            })
            .unwrap()],
        }]);
        assert_eq!(body["error"], "work_not_retained");
        assert_eq!(
            body["runs"],
            json!([{
                "run_id": "r1",
                "repos": [{
                    "repo": "/repo",
                    "reason": "not_integrated",
                    "commits": [{ "sha": "abc", "subject": "work" }],
                    "files": [],
                }],
            }])
        );
    }
}
