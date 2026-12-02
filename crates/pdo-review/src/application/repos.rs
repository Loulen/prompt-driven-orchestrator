//! `GET /runs/{run_id}/review/repos` (CORE-384): the repositories the Review
//! of a Run covers — what its repository selector lists.

use serde::Serialize;
use ts_rs::TS;

use super::failure::Outcome;
use super::repo::{alias_of, folder_name};
use super::review::Review;

/// One repository the Review covers.
#[derive(Serialize, Debug, Clone, PartialEq, Eq, TS)]
#[ts(export)]
pub struct ReviewRepo {
    /// The `repo` the review's routes take: `None` for the primary, a
    /// secondary's alias.
    pub id: Option<String>,
    /// The name the selector shows: the primary's folder, a secondary's alias.
    pub name: String,
    pub role: ReviewRepoRole,
    /// The repository on the host.
    pub path: String,
    /// The files the Run changed there (its default pair, as the Review
    /// opens it), `None` when the diff cannot be read (a snapshot gone, a
    /// branch deleted) — and for a Run of one repository, which shows no
    /// selector.
    pub files: Option<u32>,
    /// The review comments anchored there.
    pub comments: u32,
}

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum ReviewRepoRole {
    Primary,
    Secondary,
}

/// The answer of `GET /runs/<id>/review/repos`.
#[derive(Serialize, Debug, Clone, PartialEq, Eq, TS)]
#[ts(export)]
pub struct ReviewRepos {
    /// The primary first, then each writable secondary in pin order.
    pub repos: Vec<ReviewRepo>,
    /// The read-only secondaries, by alias: context, never reviewed.
    pub read_only: Vec<String>,
}

impl Review {
    /// The repositories the Review covers: the primary and the writable
    /// secondaries, each with its changed files and its comments.
    pub async fn review_repos(&self, run_id: &str) -> Outcome<ReviewRepos> {
        let run = self.run(run_id).await?;
        let comments_in = |alias: Option<&str>| {
            run.state
                .review_comments
                .iter()
                .filter(|c| alias_of(c.repo.as_deref()) == alias)
                .count() as u32
        };
        let mut repos = vec![ReviewRepo {
            id: None,
            name: folder_name(&run.repo),
            role: ReviewRepoRole::Primary,
            path: run.repo.to_string_lossy().into_owned(),
            files: None,
            comments: comments_in(None),
        }];
        for s in &run.secondaries {
            repos.push(ReviewRepo {
                id: Some(s.pin.alias.clone()),
                name: s.pin.alias.clone(),
                role: ReviewRepoRole::Secondary,
                path: s.repo.to_string_lossy().into_owned(),
                files: None,
                comments: comments_in(Some(&s.pin.alias)),
            });
        }
        // One repository: no selector shows the counts, the diff is not read twice.
        if repos.len() > 1 {
            for r in &mut repos {
                r.files = self.files_changed(run_id, &run, r.id.as_deref()).await;
            }
        }
        let read_only = run
            .state
            .target_repos
            .iter()
            .filter(|p| p.read_only)
            .map(|p| p.alias.clone())
            .collect();
        Ok(ReviewRepos { repos, read_only })
    }

    /// The files of `repo`'s default pair: its `default_from` (the remote
    /// branch when known) → its default destination, as the page opens it.
    async fn files_changed(
        &self,
        run_id: &str,
        run: &super::ports::ReviewedRun,
        repo: Option<&str>,
    ) -> Option<u32> {
        let reviewed = self.repo(run, repo).ok()?;
        let snapshot = reviewed
            .worktree
            .map(|dir| self.git.snapshot_worktree(dir).ok());
        let from = self
            .refs_of(
                run_id,
                run,
                &reviewed,
                snapshot.as_ref().map(Option::as_deref),
            )
            .default_from;
        self.structured_diff(run_id, repo, Some(from), None)
            .await
            .ok()
            .map(|d| d.files_changed)
    }
}
