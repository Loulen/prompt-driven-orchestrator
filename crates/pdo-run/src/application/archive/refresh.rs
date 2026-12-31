//! The fetch before a refusal (ADR-0142): a work read as not integrated may
//! have been merged on the remote since the last fetch. Its repositories are
//! fetched once, then the work of **every** Run is read again: a fetch prunes,
//! and may remove the tracking ref that alone held another Run's work. Any
//! other verdict fetches nothing, the remote changing nothing to it.

use std::collections::BTreeMap;
use std::time::Duration;

use futures_util::future::join_all;
use pdo_kernel::Actor;
use pdo_workspace::domain::branches::FetchErrorKind;

use super::retention::repository_losses;
use crate::application::gesture;
use crate::domain::retained_work::{not_refreshed, LossReason, RunLoss};
use crate::domain::state::RunState;
use crate::Runs;

/// How long the fetch of a repository may hold a refused archive back.
const FETCH_WITHIN: Duration = Duration::from_secs(10);

/// What a fetch asked for a verdict did.
enum Refresh {
    Done,
    /// The repository has no remote: its refs are all there is.
    NoRemote,
    /// It failed: why, and since when the refs are old.
    Failed(String),
}

/// What archiving `runs` would lose in the daemon's repositories, the remotes
/// of those it reads as not integrated asked first.
pub(super) async fn refreshed_losses(state: &Runs, runs: &[&RunState]) -> Vec<RunLoss> {
    let losses = repository_losses(state, runs).await;
    let stale = not_integrated(&losses);
    if stale.is_empty() {
        return losses;
    }
    let actor = gesture::actor().unwrap_or(Actor::LocalOperator);
    let refreshes: BTreeMap<String, Refresh> = join_all(
        stale
            .into_iter()
            .map(|(repo, run_id)| refresh(state, &actor, repo, run_id)),
    )
    .await
    .into_iter()
    .collect();
    if refreshes
        .values()
        .all(|refresh| matches!(refresh, Refresh::NoRemote))
    {
        return losses;
    }
    // A failed fetch too: one dead remote fails it, the others refreshed.
    let mut losses = repository_losses(state, runs).await;
    for loss in losses.iter_mut().flat_map(|run| run.repos.iter_mut()) {
        if loss.reason != LossReason::NotIntegrated {
            continue;
        }
        if let Some(Refresh::Failed(why)) = refreshes.get(&loss.repo) {
            loss.detail = Some(why.clone());
        }
    }
    losses
}

/// The repositories a loss reads as not integrated, each once, with the first
/// Run that has work there.
fn not_integrated(losses: &[RunLoss]) -> BTreeMap<String, String> {
    let mut repos = BTreeMap::new();
    for run in losses {
        for loss in &run.repos {
            if loss.reason == LossReason::NotIntegrated {
                repos
                    .entry(loss.repo.clone())
                    .or_insert_with(|| run.run_id.clone());
            }
        }
    }
    repos
}

/// Fetch `repo` for `actor`, in the Projet of `run_id`.
async fn refresh(state: &Runs, actor: &Actor, repo: String, run_id: String) -> (String, Refresh) {
    let project = state.run_project(&run_id);
    let error = state
        .projects
        .refresh_remotes(actor, &repo, project.as_deref(), FETCH_WITHIN)
        .await;
    let refresh = match error {
        None => Refresh::Done,
        Some(error) if error.kind == FetchErrorKind::NoRemote => Refresh::NoRemote,
        Some(error) => {
            // Read after the attempt: it leaves the date as it was, and the
            // fetch it may have waited for may have succeeded since.
            let (git, path) = (state.runner.runner().clone(), repo.clone());
            let last_fetch = tokio::task::spawn_blocking(move || git.last_fetch_at(path.as_ref()))
                .await
                .unwrap_or_default();
            Refresh::Failed(not_refreshed(&error.message, last_fetch.as_deref()))
        }
    };
    (repo, refresh)
}
