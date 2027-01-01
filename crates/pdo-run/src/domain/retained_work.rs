//! The **Travail retenu** of a Run (CONTEXT.md, ADR-0142): whether archiving it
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
    /// What the clone of its provided Runner holds that its remote does
    /// not: uncommitted files, commits never pushed (or a clone git there
    /// could not read).
    RunnerClone,
    /// Its provided Runner could not tell the state of its clone
    /// (unreachable, silent, a peer below the revision that tells it).
    RunnerUnreachable,
    /// The Run is set aside: only its Point de reprise, which its archive
    /// deletes, holds that work.
    SetAside,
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
    /// Why git could not tell, for [`LossReason::Unreadable`]; why the
    /// Runner could not, for [`LossReason::RunnerUnreachable`]; why the refs
    /// it was read from are old, for [`LossReason::NotIntegrated`]
    /// ([`not_refreshed`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The provided Runner whose clone it is, for
    /// [`LossReason::RunnerClone`] and [`LossReason::RunnerUnreachable`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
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
        runner: None,
    })
}

/// Why a [`LossReason::NotIntegrated`] is as old as the last fetch: the one
/// asked for it failed (`error`, on one line), the last that succeeded being
/// of `last_fetch` (RFC 3339), `None` when the repository never fetched.
pub fn not_refreshed(error: &str, last_fetch: Option<&str>) -> String {
    let reason = error.split_whitespace().collect::<Vec<_>>().join(" ");
    let as_of = match last_fetch {
        Some(at) => {
            let at = chrono::DateTime::parse_from_rfc3339(at).map_or_else(
                |_| at.to_string(),
                |at| at.to_utc().format("%Y-%m-%d %H:%M UTC").to_string(),
            );
            format!("Verdict as of the last fetch, {at}.")
        }
        None => "This repository was never fetched.".to_string(),
    };
    format!("Could not refresh from the remote ({reason}). {as_of}")
}

/// What a provided Runner said of the clone of a Run: the files and commits
/// its remote does not hold, and why git there could not tell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CloneFacts {
    pub files: Vec<String>,
    /// How many more uncommitted files the clone holds than `files` names.
    pub more_files: usize,
    pub commits: Vec<LostCommit>,
    pub unreadable: Option<String>,
}

/// What archiving loses in the clone the Runner `runner` holds of a Run of
/// `repo`, `None` when it holds nothing its remote does not. `Err`: why the
/// Runner could not tell, never read as clean.
pub fn clone_loss(
    repo: &str,
    runner: &str,
    answer: Result<CloneFacts, String>,
) -> Option<RepoLoss> {
    let loss = match answer {
        Err(why) => cannot_tell(repo, LossReason::RunnerUnreachable, why),
        Ok(facts) => facts_loss(repo, LossReason::RunnerClone, facts)?,
    };
    Some(RepoLoss {
        runner: Some(runner.to_string()),
        ..loss
    })
}

/// What archiving a Run of `repo` set aside loses with its Point de reprise,
/// `None` when that holds nothing its remote's branches do not. `Err`: why it
/// could not be read, never read as clean.
pub fn aside_loss(repo: &str, answer: Result<CloneFacts, String>) -> Option<RepoLoss> {
    match answer {
        Err(why) => {
            let why = format!("its resume point could not be read: {why}");
            Some(cannot_tell(repo, LossReason::Unreadable, why))
        }
        Ok(facts) => facts_loss(repo, LossReason::SetAside, facts),
    }
}

fn cannot_tell(repo: &str, reason: LossReason, why: String) -> RepoLoss {
    RepoLoss {
        repo: repo.to_string(),
        reason,
        commits: Vec::new(),
        files: Vec::new(),
        detail: Some(why),
        runner: None,
    }
}

fn facts_loss(repo: &str, reason: LossReason, facts: CloneFacts) -> Option<RepoLoss> {
    if facts == CloneFacts::default() {
        return None;
    }
    let more = (facts.more_files > 0)
        .then(|| format!("{} more uncommitted file(s) not listed", facts.more_files));
    let detail = match (facts.unreadable, more) {
        (Some(why), Some(more)) => Some(format!("{why}; {more}")),
        (why, more) => why.or(more),
    };
    Some(RepoLoss {
        repo: repo.to_string(),
        reason,
        commits: facts.commits,
        files: facts.files,
        detail,
        runner: None,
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
    fn a_failed_refresh_is_said_on_one_line_with_the_last_fetch() {
        assert_eq!(
            not_refreshed(
                "fatal: unable to access:\n  Could not resolve host\n",
                Some("2026-12-28T14:42:31.123+01:00")
            ),
            "Could not refresh from the remote (fatal: unable to access: Could not resolve host). \
             Verdict as of the last fetch, 2026-12-28 13:42 UTC."
        );
        assert_eq!(
            not_refreshed("git fetch did not finish within 10s", None),
            "Could not refresh from the remote (git fetch did not finish within 10s). \
             This repository was never fetched."
        );
    }

    #[test]
    fn a_clean_clone_loses_nothing_and_a_runner_that_cannot_tell_is_never_clean() {
        assert_eq!(clone_loss("/repo", "r1", Ok(CloneFacts::default())), None);
        let unreachable = clone_loss("/repo", "r1", Err("cannot reach".into())).unwrap();
        assert_eq!(unreachable.reason, LossReason::RunnerUnreachable);
        assert_eq!(unreachable.detail.as_deref(), Some("cannot reach"));
        assert_eq!(unreachable.runner.as_deref(), Some("r1"));
        let unreadable = clone_loss(
            "/repo",
            "r1",
            Ok(CloneFacts {
                unreadable: Some("no HEAD".into()),
                ..CloneFacts::default()
            }),
        );
        assert_eq!(unreadable.unwrap().reason, LossReason::RunnerClone);
        let many = clone_loss(
            "/repo",
            "r1",
            Ok(CloneFacts {
                more_files: 3,
                ..CloneFacts::default()
            }),
        )
        .unwrap();
        assert_eq!(many.reason, LossReason::RunnerClone);
        assert_eq!(
            many.detail.as_deref(),
            Some("3 more uncommitted file(s) not listed")
        );
    }

    #[test]
    fn the_clone_names_its_files_and_commits_with_its_runner() {
        let loss = clone_loss(
            "/repo",
            "r1",
            Ok(CloneFacts {
                files: vec!["worktree/notes.txt".into()],
                commits: vec![commit()],
                ..CloneFacts::default()
            }),
        )
        .unwrap();
        let wire = serde_json::to_value(&loss).unwrap();
        assert_eq!(
            wire,
            json!({
                "repo": "/repo",
                "reason": "runner_clone",
                "commits": [{ "sha": "abc", "subject": "work" }],
                "files": ["worktree/notes.txt"],
                "runner": "r1",
            })
        );
    }

    #[test]
    fn a_resume_point_loses_what_it_holds_and_one_nobody_can_read_is_never_clean() {
        assert_eq!(aside_loss("/repo", Ok(CloneFacts::default())), None);
        let held = CloneFacts {
            files: vec!["worktree/notes.txt".into()],
            commits: vec![commit()],
            ..CloneFacts::default()
        };
        assert_eq!(
            serde_json::to_value(aside_loss("/repo", Ok(held))).unwrap(),
            json!({
                "repo": "/repo",
                "reason": "set_aside",
                "commits": [{ "sha": "abc", "subject": "work" }],
                "files": ["worktree/notes.txt"],
            })
        );
        let unread = aside_loss("/repo", Err("no route".into())).unwrap();
        assert_eq!(unread.reason, LossReason::Unreadable);
        assert_eq!(
            unread.detail.as_deref(),
            Some("its resume point could not be read: no route")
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
