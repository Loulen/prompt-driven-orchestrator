//! The clone of a Run on its provided Runner, in the **Travail retenu** of
//! an archive (ADR draft-archiver-verifie-que-le-travail-est-retenu): the
//! Runner is asked what its clone holds that the Run's remote does not
//! (uncommitted files, commits never pushed). A Runner that cannot tell
//! (unreachable, silent, too old) makes the Run's work not retained. Each
//! Runner is waited on [`CLONE_STATE_DEADLINE`] at most, all at once.
//!
//! Only a Run assigned to a provided Runner is asked: one set aside gave its
//! Affectation back, and its former Runner tidies its clone away at its next
//! list of entrusted Runs (ADR-0136), its work pushed as its Point de reprise.

use std::time::Duration;

use futures_util::future::join_all;

use crate::application::paths::effective_repo_root;
use crate::domain::merge_state::last_delivered_head;
use crate::domain::retained_work::{clone_loss, CloneFacts, LostCommit, RepoLoss};
use crate::domain::run_refs::tip_branch;
use crate::domain::state::RunState;
use crate::Runs;

/// How long an archive waits for a Runner to tell the state of a clone:
/// past it, the Runner is unreachable.
pub(super) const CLONE_STATE_DEADLINE: Duration = Duration::from_secs(6);

/// What the clones of `runs` on their provided Runners would lose, by Run;
/// nothing for a Run on the embedded Runner.
pub(super) async fn clone_losses(state: &Runs, runs: &[&RunState]) -> Vec<(String, RepoLoss)> {
    let asks = runs
        .iter()
        .filter(|run| state.runners().runner_of(&run.run_id).is_some())
        .map(|run| clone_loss_of(state, run));
    join_all(asks).await.into_iter().flatten().collect()
}

async fn clone_loss_of(state: &Runs, run: &RunState) -> Option<(String, RepoLoss)> {
    let repo = effective_repo_root(state, run);
    let pushed = pushed_commits(state, run, &repo).await;
    let runners = state.runners().clone();
    let run_id = run.run_id.clone();
    let ask = tokio::task::spawn_blocking(move || runners.clone_state(&run_id, &pushed));
    let (runner, answer) = match tokio::time::timeout(CLONE_STATE_DEADLINE, ask).await {
        Ok(Ok(Some((runner, answer)))) => (runner, answer),
        // Moved back to the embedded Runner meanwhile: no clone left.
        Ok(Ok(None)) => return None,
        Ok(Err(e)) => (runner_of(state, run), Err(format!("the ask crashed: {e}"))),
        Err(_) => (
            runner_of(state, run),
            Err(format!(
                "the Runner did not answer within {} s",
                CLONE_STATE_DEADLINE.as_secs()
            )),
        ),
    };
    let answer = answer.map(|clone| CloneFacts {
        files: clone.files,
        more_files: clone.more_files,
        commits: clone
            .commits
            .into_iter()
            .map(|c| LostCommit {
                sha: c.sha,
                subject: c.subject,
            })
            .collect(),
        unreadable: clone.unreadable,
    });
    let loss = clone_loss(&repo.to_string_lossy(), &runner, answer)?;
    Some((run.run_id.clone(), loss))
}

fn runner_of(state: &Runs, run: &RunState) -> String {
    state
        .runners()
        .runner_of(&run.run_id)
        .map(|id| id.to_string())
        .unwrap_or_default()
}

/// The commits the daemon knows the Runner pushed: the head of the Run's
/// branch in the daemon's repository (its mirror follows every push), its
/// remote-tracking copy, and the head its last delivery recorded.
async fn pushed_commits(state: &Runs, run: &RunState, repo: &std::path::Path) -> Vec<String> {
    let branch = tip_branch(&run.run_id);
    let git = state.runner();
    let mut pushed: Vec<String> = [
        format!("refs/heads/{branch}"),
        format!("refs/remotes/origin/{branch}"),
    ]
    .iter()
    .filter(|full| git.ref_exists(repo, full))
    .filter_map(|full| git.rev_parse(repo, full))
    .collect();
    if let Ok(events) = state.store().events(&run.run_id).await {
        pushed.extend(last_delivered_head(&events));
    }
    pushed.sort();
    pushed.dedup();
    pushed
}
