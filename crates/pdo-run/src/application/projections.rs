//! Every Run of the log, projected, with the child-awaiting overlay applied
//! (#588 / ADR-0069 §4): a Run whose descendant waits on its user reads as
//! awaiting too, derived on read and never written.

use crate::application::ports::EventStore;
use crate::domain::child_awaiting;
use crate::domain::projection::project;
use crate::domain::run_cost::tree::RunTree;
use crate::domain::run_summary::RunSummary;
use crate::domain::session_run::scope::Sessions;
use crate::domain::state::{RunState, RunStatus};

/// Project every Run of `store` and apply the overlay. A Run whose log cannot
/// be read is left out.
pub async fn project_all_overlaid(store: &dyn EventStore) -> Vec<RunState> {
    let Ok(run_ids) = store.run_ids(Sessions::Shown).await else {
        return Vec::new();
    };
    let mut states = project_runs(store, run_ids).await;
    child_awaiting::overlay(&mut states);
    states
}

/// `run_id` and its descendants, projected without the overlay: what a
/// gesture on a Run and its children needs, without the rest of the instance.
pub async fn project_family(store: &dyn EventStore, run_id: &str) -> anyhow::Result<Vec<RunState>> {
    let family = family_of(run_id, &store.summaries(Sessions::Shown).await?);
    Ok(project_runs(store, family).await)
}

/// [`project_family`], the overlay applied.
pub async fn project_family_overlaid(store: &dyn EventStore, run_id: &str) -> Vec<RunState> {
    match project_family(store, run_id).await {
        Ok(mut states) => {
            child_awaiting::overlay(&mut states);
            states
        }
        Err(_) => project_all_overlaid(store).await,
    }
}

/// Project `run_ids`; one whose log cannot be read is left out.
async fn project_runs(store: &dyn EventStore, run_ids: Vec<String>) -> Vec<RunState> {
    let mut states = Vec::new();
    for run_id in run_ids {
        let Ok(events) = store.events(&run_id).await else {
            continue;
        };
        if let Some(run_state) = project(&events) {
            states.push(run_state);
        }
    }
    states
}

/// Replace `run` by its overlaid twin when it has a descendant awaiting its
/// user. A Run with no child at all is left untouched without projecting the
/// store, and so is one whose Résumés (ADR-0084) show no descendant awaiting:
/// the common cases stay cheap, only an actual lift projects the Run and its
/// descendants (for the node banner, which needs the child's nodes).
pub async fn overlay_child_awaiting(store: &dyn EventStore, run: &mut RunState) {
    if run.status != RunStatus::Running {
        return;
    }
    if !store.has_children(&run.run_id).await {
        return;
    }
    if let Ok(mut summaries) = store.summaries(Sessions::Shown).await {
        child_awaiting::overlay(&mut summaries);
        let lifted = summaries
            .iter()
            .find(|summary| summary.run_id == run.run_id)
            .is_some_and(|summary| summary.status == RunStatus::AwaitingUser);
        if !lifted {
            return;
        }
    }
    let overlaid = project_family_overlaid(store, &run.run_id).await;
    if let Some(found) = overlaid.into_iter().find(|r| r.run_id == run.run_id) {
        *run = found;
    }
}

/// `run_id` and its descendants, in the order of the log's `run_ids`: the
/// overlay names the first awaiting child it meets.
fn family_of(run_id: &str, summaries: &[RunSummary]) -> Vec<String> {
    let links = summaries
        .iter()
        .map(|s| (s.run_id.as_str(), s.parent_run_id.as_deref()));
    let mut family: Vec<String> = RunTree::from_links(links)
        .descendants(run_id)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    family.push(run_id.to_string());
    family.sort_unstable_by(|a, b| b.cmp(a));
    family
}
