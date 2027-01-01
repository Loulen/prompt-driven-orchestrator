//! A node relaunched after its Runner was lost: the Run moves to the Runner
//! a new Affectation names, from the last commit the lost one pushed. The same
//! for a Run that ended set aside, which is on no Runner, before anything of it
//! starts again.

use std::path::PathBuf;

use pdo_extension_api::{AssignmentRequest, RunnerId};
use pdo_runner::application::registry::Placed;
use tracing::info;

use super::{record_assignment_with, runner_lost_since_assignment, Assigned};
use crate::application::events::load_events;
use crate::application::paths::effective_repo_root;
use crate::domain::departure::{ended_set_aside_from, Why};
use crate::domain::projection;
use crate::Runs;

/// Where a relaunch moved a Run whose Runner was lost, or that ended set aside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    /// The Runner it left: lost, or set aside from.
    pub lost: RunnerId,
    /// How people read that Runner.
    pub from: String,
    /// Why it left it.
    pub why: Why,
    /// The Point de reprise its worktree was restored from there (ADR-0133).
    pub resume_point: Option<String>,
}

impl Runs {
    /// Before anything of a Run that ended starts again: one that ended set
    /// aside gave its place back, and asks for one as its Reprise would have
    /// ([`Self::relaunch_elsewhere`]), whether it did. Nothing for any other
    /// Run. `Err` says why it has none: nothing of it may start then, least of
    /// all on the daemon's machine, where it never was.
    pub(crate) async fn placed_again(&self, run_id: &str) -> Result<bool, String> {
        if self.runners().runner_of(run_id).is_some() {
            return Ok(false);
        }
        let events = load_events(self, run_id)
            .await
            .map_err(|e| format!("{e:#}"))?;
        if ended_set_aside_from(&events).is_none() {
            return Ok(false);
        }
        let moved = Box::pin(self.relaunch_elsewhere(run_id)).await?;
        Ok(moved.is_some())
    }

    /// Before a node of `run_id` is started again: when the Runner the Run is
    /// on was lost since its last Affectation, ask for a new one (with
    /// `relaunch_of`) as the Run's creator, as a Reprise asks it (CORE-528:
    /// never without an actor, whoever relaunches), reset the mirror to the
    /// last commit the lost Runner pushed, clone the Run on the new Runner (or
    /// keep the mirror as the embedded Runner's worktree), restore there the
    /// Point de reprise of its worktree when it is newer (ADR-0133), and
    /// record it. The same for a Run that ended set aside, which is on no
    /// Runner. `Ok(None)` with nothing done otherwise; `Err` says why the
    /// Run cannot be moved.
    pub async fn relaunch_elsewhere(&self, run_id: &str) -> Result<Option<Moved>, String> {
        // The Run's turn, held to the end: what the lost Runner declares if it
        // comes back meanwhile is ruled on once the Run has moved (CORE-502).
        let _turn = self.rebinding.turn(run_id).await;
        let events = load_events(self, run_id)
            .await
            .map_err(|e| format!("{e:#}"))?;
        let Some(state) = projection::project(&events) else {
            return Ok(None);
        };
        // Ended while set aside, it gave its place back: it asks for one
        // again, as its Reprise would have. Still set aside, only its Reprise
        // brings it back.
        let aside = ended_set_aside_from(&events).filter(|_| state.affectation.set_aside.is_none());
        let set_aside = aside.is_some();
        let left = aside.map(String::from);
        let Some(lost) = left.or_else(|| runner_lost_since_assignment(&events)) else {
            return Ok(None);
        };
        let repo = effective_repo_root(self, &state);
        let runners = self.runners().clone();
        let lost_id = RunnerId::new(lost.clone());
        // The mirror at the last commit the lost Runner pushed.
        let (run, root) = (run_id.to_string(), repo.clone());
        let reset = {
            let runners = runners.clone();
            tokio::task::spawn_blocking(move || runners.reset_mirror(&run, &root))
                .await
                .map_err(|e| e.to_string())?
        };
        match reset {
            Ok(Some(head)) => {
                info!("run {run_id}: mirror reset to {head}, last pushed by `{lost}`")
            }
            Ok(None) => {}
            Err(e) => return Err(format!("the mirror could not be reset: {e:#}")),
        }
        let harnesses =
            crate::application::agent_chain::run_harnesses_of(self, run_id, &state).await;
        let request = AssignmentRequest::new(run_id)
            .in_project(self.run_project(run_id))
            // A Run older than its creator's record: the instance's operator.
            .by(Some(
                state
                    .created_by
                    .clone()
                    .unwrap_or(pdo_kernel::Actor::LocalOperator),
            ))
            .sandboxed(!state.sandbox.is_off())
            .without_repository(state.place.no_repo)
            .of_session(state.session.is_some())
            .holding_no_place(state.holds_no_place());
        let request = match set_aside {
            true => request.resuming(Some(lost_id.clone())),
            false => request.relaunching(Some(lost_id.clone())),
        };
        let request = harnesses.asked_in(request);
        // Not moved: on the lost Runner still, on none once set aside.
        let stays = || runners.record(run_id, (!set_aside).then(|| lost_id.clone()));
        // A relaunch cannot wait: the node stays interrupted, and the next
        // relaunch asks again.
        // The mode it ran with is settled: under a Plancher imposé, a Run that
        // ran outside a Sandbox does not come back on the embedded Runner.
        let floor = self.floor_of_started(&state);
        let affectation = match floor.place(&runners, request, repo.clone()).await? {
            Placed::On(affectation) => affectation,
            Placed::Waits(why) => {
                stays();
                if let Some(why) = why.filter(|_| floor.excludes_embedded()) {
                    return Err(format!(
                        "the Run runs outside a Sandbox, and {why}: relaunch it once a \
                         remote Runner can carry it"
                    ));
                }
                return Err("no Runner that can carry the Run has a free place: \
                            relaunch it once one has"
                    .into());
            }
            Placed::Refused(refusal) => {
                stays();
                return Err(crate::application::run_queue::refused_sentence(&refusal));
            }
        };
        if let Some(new_id) = &affectation.runner {
            let new = runners.name_of(new_id);
            // A Runner that cannot take the Run: its Affectation is forgotten
            // (its provider told), the Run stays on the lost one, and the
            // next relaunch asks again.
            let forget = |why: String| {
                runners.forget(run_id);
                stays();
                why
            };
            let provided = runners
                .fresh(new_id)
                .ok_or_else(|| forget(format!("the Runner `{new}` cannot be reached")))?;
            let secondaries: Vec<(PathBuf, PathBuf, String)> = state
                .target_repos
                .iter()
                .map(|pin| {
                    (
                        PathBuf::from(&pin.repo),
                        pdo_workspace::domain::worktree_layout::secondary_snapshot_path(
                            &repo, run_id, &pin.alias,
                        ),
                        pin.sha.clone(),
                    )
                })
                .collect();
            let (run, root) = (run_id.to_string(), repo.clone());
            let back = *new_id == lost_id;
            let taking = move || provided.take_over(&run, &root, &secondaries, back);
            tokio::task::spawn_blocking(taking)
                .await
                .map_err(|e| forget(e.to_string()))?
                .map_err(|e| forget(format!("the Runner `{new}` could not take the Run: {e:#}")))?;
        }
        // ADR-0133: what the nodes of the Run's worktree left at their last
        // turn end, when it is newer than the last commit delivered; on the
        // embedded Runner too, fetched through the lost one (CORE-528).
        let resume_point =
            crate::application::resume_point::restore_run_worktree(self, &state, Some(&lost_id))
                .await;
        if set_aside {
            crate::application::resume_point::restore_nodes_set_aside(
                self, &events, &state, &lost_id,
            )
            .await;
        }
        let moved = Moved {
            lost: lost_id.clone(),
            from: runners.name_of(&lost_id),
            why: match set_aside {
                true => Why::SetAside,
                false => Why::RunnerLost,
            },
            resume_point,
        };
        info!(
            "run {run_id}: relaunched from {} Runner `{lost}` onto {}",
            match set_aside {
                true => "the former",
                false => "lost",
            },
            affectation
                .runner
                .as_ref()
                .map(|r| format!("Runner `{}`", runners.name_of(r)))
                .unwrap_or_else(|| "the embedded Runner".into())
        );
        let assigned = Assigned {
            runner: affectation.runner,
            name: affectation.name,
            waits: false,
        };
        let from = if set_aside {
            "resumed_from"
        } else {
            "relaunch_of"
        };
        let provenance = serde_json::json!({ from: lost_id.as_str() });
        Box::pin(record_assignment_with(self, run_id, &assigned, provenance)).await;
        // Set aside before: the Runner it left keeps nothing of it.
        runners.runs_again(run_id);
        Ok(Some(moved))
    }
}
