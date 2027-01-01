//! The work of a Run set aside (ADR-0133), in the **Travail retenu** of an
//! archive (ADR-0142): it is on no Runner, its uncommitted files and the
//! commits it never pushed are in its Points de reprise, which its archive
//! deletes. They are read on its remote, from the daemon's repository, so
//! whether the Runner it left still runs changes nothing. Only its writable
//! secondary repositories, in no Point de reprise, are asked of that Runner,
//! which keeps the Run's copy. What cannot be read is not retained.

use std::time::Duration;

use futures_util::future::join_all;
use pdo_runner::domain::contract::CloneState;
use pdo_runner::domain::resume_point::{resume_point_ref, AsideQuery};

use super::runner_clone::{facts_of, pushed_commits};
use crate::application::node::launch::node_run_isolation;
use crate::application::paths::effective_repo_root;
use crate::application::resume_point::{former, last_provided_runner};
use crate::domain::departure::{iterations_last_set_aside, work_still_aside};
use crate::domain::event::Event;
use crate::domain::retained_work::{aside_loss, RepoLoss};
use crate::domain::run_refs::tip_branch;
use crate::domain::state::{NodeStatus, RunState};
use crate::Runs;

/// How long an archive waits for the remote of a Run set aside: past it, its
/// Points de reprise cannot be read.
const REMOTE_DEADLINE: Duration = Duration::from_secs(20);

/// What the Points de reprise of `runs` would lose, by Run; nothing for a Run
/// whose work is not set aside, nor for a Run without a repository.
pub(super) async fn aside_losses(state: &Runs, runs: &[&RunState]) -> Vec<(String, RepoLoss)> {
    let reads = runs
        .iter()
        .filter(|run| !run.place.no_repo)
        .map(|run| aside_loss_of(state, run));
    join_all(reads).await.into_iter().flatten().collect()
}

async fn aside_loss_of(state: &Runs, run: &RunState) -> Option<(String, RepoLoss)> {
    let repo = effective_repo_root(state, run);
    let told = |answer| {
        let loss = aside_loss(&repo.to_string_lossy(), answer)?;
        Some((run.run_id.clone(), loss))
    };
    let events = match state.store().events(&run.run_id).await {
        Ok(events) => events,
        Err(e) => return told(Err(format!("the Run's journal: {e:#}"))),
    };
    if !work_still_aside(&events) {
        return None;
    }
    let last = former(state, run, last_provided_runner(&events)?);
    let branch = format!("refs/heads/{}", tip_branch(&run.run_id));
    let (held, worktree) = refs_of(&events, run);
    let query = AsideQuery {
        held,
        worktree,
        head: state.runner().rev_parse(&repo, &branch),
        pushed: pushed_commits(state, run, &repo).await,
    };
    let secondaries = run.target_repos.iter().any(|pin| !pin.read_only);
    let (runners, run_id) = (state.runners().clone(), run.run_id.clone());
    let read = tokio::task::spawn_blocking(move || {
        let mut work = runners.work_set_aside(&run_id, &query, &last)?;
        if secondaries {
            let copy = runners.copy_left_on(&run_id, &query.pushed, &last.id);
            with_secondaries(&mut work, copy);
        }
        Ok(work)
    });
    let answer = match tokio::time::timeout(REMOTE_DEADLINE, read).await {
        Ok(Ok(answer)) => answer,
        Ok(Err(e)) => Err(format!("the read crashed: {e}")),
        Err(_) => Err(format!(
            "its remote did not answer within {} s",
            REMOTE_DEADLINE.as_secs()
        )),
    };
    told(answer.map(facts_of))
}

/// The hidden refs that may hold work of `run`: those that count whatever the
/// Run's branch became (what its last Mise de côté pushed, and the isolated
/// iterations that did not finish), then the others of its worktree, left out
/// when that Mise de côté pushed one: it holds the whole worktree.
fn refs_of(events: &[Event], run: &RunState) -> (Vec<String>, Vec<String>) {
    let run_id = run.run_id.as_str();
    let mut held = Vec::new();
    let mut worktree_held = false;
    for (node_id, iter) in iterations_last_set_aside(events) {
        let isolated = node_run_isolation(events, run, &node_id, iter);
        worktree_held |= !isolated;
        held.push(resume_point_ref(run_id, &node_id, isolated.then_some(iter)));
    }
    let mut worktree = Vec::new();
    for (node_id, node) in &run.nodes {
        if !worktree_held {
            worktree.push(resume_point_ref(run_id, node_id, None));
        }
        let laps = node.iterations.iter().map(|lap| lap.iter);
        for iter in laps.chain([node.iter]) {
            let status = node.lap_status(iter);
            let finished = matches!(status, Some(NodeStatus::Completed | NodeStatus::Skipped));
            let isolated = resume_point_ref(run_id, node_id, Some(iter));
            if !finished && !held.contains(&isolated) {
                held.push(isolated);
            }
        }
    }
    (held, worktree)
}

/// Add to `work` what `copy`, the one the Runner it left keeps, holds of its
/// secondary repositories.
fn with_secondaries(work: &mut CloneState, copy: Result<CloneState, String>) {
    let copy = copy.unwrap_or_else(|why| CloneState {
        unreadable: Some(format!(
            "its secondary repositories could not be read: {why}"
        )),
        ..CloneState::default()
    });
    let files = copy.files.into_iter();
    work.files.extend(files.filter(|f| f.starts_with("repos/")));
    work.more_files += copy.more_files;
    for commit in copy.commits {
        if !work.commits.contains(&commit) {
            work.commits.push(commit);
        }
    }
    work.unreadable = work.unreadable.take().or(copy.unreadable);
}
