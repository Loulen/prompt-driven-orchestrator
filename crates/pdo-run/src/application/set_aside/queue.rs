//! The Runs that wait for a Runner to **resume** (ADR-0133) go ahead of the
//! new ones: each walk of the queue asks for them first, in the order their
//! Reprise was asked, up to the first one that still waits. And what a node
//! set aside takes back on the Runner its Reprise goes to.

use std::sync::Arc;

use pdo_runner::domain::contract::ConversationQuery;
use tracing::warn;

use crate::application::node::launch::{
    find_launch_claude_root, find_launch_harness, find_launch_session_id, node_run_isolation,
};
use crate::domain::event::Event;
use crate::domain::run_summary::RunSummary;
use crate::domain::session_run::scope::Sessions;
use crate::domain::state::{RunState, SetAsidePhase};
use crate::Runs;

/// The Runs whose Reprise waits for a Runner, or was under way when the
/// daemon stopped, among `summaries`: in the order their Reprise was asked.
pub fn resumes_in_order(summaries: &[RunSummary]) -> Vec<(String, SetAsidePhase)> {
    let mut asked: Vec<(&str, &str, SetAsidePhase)> = summaries
        .iter()
        .filter(|s| s.status.is_live())
        .filter_map(|s| {
            let aside = s.set_aside.as_ref()?;
            (aside.phase != SetAsidePhase::SetAside).then(|| {
                (
                    aside.resume_asked_at.as_deref().unwrap_or(""),
                    s.run_id.as_str(),
                    aside.phase,
                )
            })
        })
        .collect();
    asked.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    asked
        .into_iter()
        .map(|(_, run_id, phase)| (run_id.to_string(), phase))
        .collect()
}

/// The place of each Run that waits for a Runner to resume, `1` for the next.
pub fn resume_ranks(summaries: &[RunSummary]) -> std::collections::HashMap<String, u32> {
    resumes_in_order(summaries)
        .into_iter()
        .filter(|(_, phase)| *phase == SetAsidePhase::Waiting)
        .map(|(run_id, _)| run_id)
        .zip(1..)
        .collect()
}

impl Runs {
    /// The place of each Run that waits for a Runner to resume, over every
    /// Run.
    pub async fn resume_ranks(&self) -> std::collections::HashMap<String, u32> {
        match self.store().summaries(Sessions::Shown).await {
            Ok(summaries) => resume_ranks(&summaries),
            Err(e) => {
                warn!("the Runs that wait to resume could not be read: {e:#}");
                Default::default()
            }
        }
    }

    /// Ask again for the Runs that wait for a Runner to resume, first in
    /// line first; a Reprise the daemon's restart cut is taken up again.
    /// `false` when one still waits: the new Runs wait behind it.
    pub(crate) async fn walk_resumes(self: &Arc<Self>, summaries: &[RunSummary]) -> bool {
        for (run_id, phase) in resumes_in_order(summaries) {
            if phase == SetAsidePhase::Resuming {
                let resumer = self.clone();
                tokio::spawn(async move { resumer.finish_resume(&run_id).await });
                continue;
            }
            let placed = {
                let turn = super::turn_of(&run_id);
                let _turn = turn.lock().await;
                // Asked meanwhile, or resumed: its own ask placed it.
                match self.set_aside_of(&run_id).await {
                    Ok(Some(aside)) if aside.phase == SetAsidePhase::Waiting => {
                        Box::pin(self.place_resume(&run_id, true)).await.phase
                    }
                    _ => continue,
                }
            };
            match placed {
                SetAsidePhase::Waiting => return false,
                SetAsidePhase::Resuming => {
                    let resumer = self.clone();
                    tokio::spawn(async move { resumer.finish_resume(&run_id).await });
                }
                SetAsidePhase::SetAside => {}
            }
        }
        true
    }
}

/// What the node set aside takes back on the Runner its Run is on now: its
/// isolated sub-worktree and its Point de reprise, then its conversation
/// from the daemon's mirror. `Err` says why it cannot resume.
pub(super) async fn bring_back(
    state: &Runs,
    events: &[Event],
    run_state: &RunState,
    node_id: &str,
    iter: i64,
) -> Result<(), String> {
    crate::application::resume_point::restore_isolated_node(
        state,
        events,
        run_state,
        (node_id, iter),
        None,
    )
    .await?;
    let session_id = find_launch_session_id(events, node_id, iter)
        .ok_or_else(|| "its session has no identity to resume".to_string())?;
    let isolated = node_run_isolation(events, run_state, node_id, iter);
    let query = ConversationQuery {
        run_id: run_state.run_id.clone(),
        harness: find_launch_harness(events, node_id, iter)
            .unwrap_or_else(|| pdo_harness::registry::CLAUDE.to_string()),
        working_dir: crate::application::paths::node_working_dir(
            state, run_state, node_id, iter, isolated,
        ),
        claude_root: find_launch_claude_root(events, node_id, iter),
        session_id: Some(session_id),
    };
    let runners = state.runners().clone();
    match tokio::task::spawn_blocking(move || runners.send_conversation(&query)).await {
        Ok(Ok(true)) => Ok(()),
        Ok(Ok(false)) => Err("the daemon's mirror holds no conversation to send".into()),
        Ok(Err(e)) => {
            warn!("{node_id} iter {iter}'s conversation not sent: {e:#}");
            Err(format!("its conversation was not sent: {e:#}"))
        }
        Err(e) => Err(e.to_string()),
    }
}
