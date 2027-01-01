//! What the Reprise of a Run set aside brings back on its Runner
//! (ADR-0133): its workspace taken over there, then each node's session
//! resumed by its identity, told where it went.

use std::path::PathBuf;

use pdo_extension_api::RunnerId;
use pdo_runner::AttemptKey;
use tracing::warn;

use crate::application::affectation::{record_assignment_with, Assigned};
use crate::application::events::{append_event, load_events};
use crate::application::node::late_launch::moved_on;
use crate::application::node::launch::node_run_isolation;
use crate::application::paths::{effective_repo_root, node_working_dir, run_dir};
use crate::application::session_run::book::place_of;
use crate::domain::attempt::current_key;
use crate::domain::declared_wait::declared_again;
use crate::domain::event::{Event, EventKind};
use crate::domain::projection;
use crate::domain::set_aside::{
    cut_message, folders_now, resumed_message, session_folders_now, FolderThere, Whose,
};
use crate::domain::state::RunState;
use crate::Runs;

impl Runs {
    /// The Run's workspace cloned on `runner`, its Affectation recorded
    /// (`resumed_from`); `Err` says why it could not.
    pub(super) async fn take_over(
        &self,
        state: &RunState,
        runner: &RunnerId,
    ) -> Result<(), String> {
        let run_id = state.run_id.as_str();
        let repo = effective_repo_root(self, state);
        let name = self.runners().name_of(runner);
        let provided = self
            .runners()
            .fresh(runner)
            .ok_or_else(|| format!("the Runner `{name}` cannot be reached"))?;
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
        let previous = state
            .affectation
            .set_aside
            .as_ref()
            .and_then(|a| a.runner.clone());
        let back = previous.as_deref() == Some(runner.as_str());
        let (run, root) = (run_id.to_string(), repo.clone());
        tokio::task::spawn_blocking(move || provided.take_over(&run, &root, &secondaries, back))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("the Runner `{name}` could not take the Run: {e:#}"))?;
        let assigned = Assigned {
            runner: Some(runner.clone()),
            name: Some(name),
            waits: false,
        };
        let provenance = serde_json::json!({ "resumed_from": previous });
        record_assignment_with(self, run_id, &assigned, provenance).await;
        Ok(())
    }

    /// What the Run finds of its files on the Runner it resumes on, `back`
    /// when it is the one it left: a Run sans dépôt that went elsewhere, or
    /// whose Runner kept nothing, starts from an empty folder.
    pub(crate) fn folder_on(&self, state: &RunState, back: bool) -> FolderThere {
        let prepared = self.runners().prepared(&state.run_id);
        let kept = prepared.map_or(back, |prepared| prepared.kept_folder);
        if state.place.no_repo && !kept {
            FolderThere::Empty
        } else {
            FolderThere::AsLeft
        }
    }

    /// Where the agent of `node_id` iteration `iter`, resumed on the Runner
    /// the Run is on now, finds its paths, told as that Runner sees them.
    pub(crate) fn folders_there(
        &self,
        events: &[Event],
        state: &RunState,
        node_id: &str,
        iter: i64,
    ) -> String {
        let run_id = state.run_id.as_str();
        let there = |path: PathBuf| {
            self.runner()
                .prompt_as_sent(run_id, &path.to_string_lossy())
        };
        if let Some(place) = place_of(&self.repo_root, state) {
            return session_folders_now(&there(place.cwd), &there(place.live_dir));
        }
        let isolated = node_run_isolation(events, state, node_id, iter);
        folders_now(
            run_id,
            &there(node_working_dir(self, state, node_id, iter, isolated)),
            &there(run_dir(self, state)),
        )
    }

    /// Resume the session of the node set aside on the Runner `to`: its
    /// sub-worktree and Point de reprise, its conversation sent, then the
    /// session resumed by its identity with what it reads first (the answer
    /// kept for it; for a node `cut` at work by a Drain, that its last
    /// command may have been cut). A node that cannot is interrupted, for a
    /// person to relaunch it. Whether it resumed.
    pub(super) async fn resume_node(
        &self,
        state: &RunState,
        node_id: &str,
        iter: i64,
        (from, to, folder): (Option<&str>, &str, FolderThere),
        cut: bool,
    ) -> bool {
        let run_id = state.run_id.as_str();
        let Ok(events) = load_events(self, run_id).await else {
            return false;
        };
        // The answers kept up to now, the last ones included.
        let fresh = projection::project(&events).unwrap_or_else(|| state.clone());
        let answer = fresh
            .affectation
            .set_aside
            .as_ref()
            .and_then(|aside| aside.answer_to(node_id).cloned())
            .filter(|kept| kept.iter == iter)
            .map(|kept| kept.text);
        let news = crate::domain::secret_request::news(&fresh, node_id);
        let failure = match super::queue::bring_back(self, &events, &fresh, node_id, iter).await {
            Err(why) => Some(why),
            Ok(()) => {
                let folders = self.folders_there(&events, &fresh, node_id, iter);
                let there = (folder, folders.as_str());
                let whose = Whose::of_node(node_id);
                let (news, said) = (news.as_deref(), answer.as_deref());
                let message = match cut {
                    true => cut_message(whose, from, to, there),
                    false => resumed_message(whose, from, to, there, news, said),
                };
                let repo = effective_repo_root(self, &fresh);
                let session = pdo_session::domain::names::node_session_name(run_id, node_id, iter);
                let outcome = crate::application::node::reattach::reattach_node_session(
                    self,
                    &events,
                    &fresh,
                    &repo,
                    run_id,
                    node_id,
                    iter,
                    &session,
                    Some(message),
                    crate::application::node::reattach::Reentry::SameTentative,
                    None,
                    None,
                )
                .await;
                match outcome {
                    pdo_session::domain::pane::ReattachOutcome::Resumed => {
                        // A node cut at work carries on; one that waited
                        // still waits without an answer.
                        if answer.is_none() && news.is_none() && !cut {
                            let resumed = current_key(&events, run_id, node_id, iter);
                            self.waits_again(&fresh, &resumed).await;
                        }
                        None
                    }
                    other => Some(format!("{other:?}")),
                }
            }
        };
        let Some(why) = failure else {
            return true;
        };
        warn!("run {run_id}: {node_id} iter {iter} not resumed: {why}");
        let interrupted = Event {
            id: None,
            run_id: run_id.to_string(),
            ts: pdo_kernel::clock::now_iso(),
            kind: EventKind::NodeInterrupted,
            node_id: Some(node_id.to_string()),
            iter: Some(iter),
            payload: Some(crate::domain::projection::interrupt_payload(
                "resume_failed",
                format!(
                    "resume_failed: {} could not resume on Runner `{to}` ({why}); relaunch it{}",
                    crate::domain::set_aside::named(node_id),
                    if answer.is_some() {
                        ", then answer it again: the answer kept for it was not delivered"
                    } else {
                        ""
                    }
                ),
            )),
        };
        if let Err(e) = append_event(self, &interrupted).await {
            warn!("run {run_id}: {node_id} iter {iter} not interrupted: {e:#}");
        }
        // A session whose agent is gone is over, its Run with it.
        if state.session.is_some() {
            Box::pin(self.settle_session(run_id)).await;
        }
        false
    }

    /// A node resumed with nobody's answer still waits for one: its wait as
    /// it was before it was set aside (its session back reads it too). Not one
    /// that moved on while its session launched (CORE-690).
    async fn waits_again(&self, before: &RunState, key: &AttemptKey) {
        if let Ok(events) = load_events(self, &before.run_id).await {
            if projection::project(&events).is_some_and(|run| moved_on(&events, &run, key)) {
                return;
            }
        }
        let (node_id, iter) = (key.node_id.as_str(), key.iter);
        let awaiting = before.nodes.get(node_id).and_then(|n| n.awaiting.as_ref());
        let payload = match awaiting {
            Some(wait) => declared_again(wait),
            None => serde_json::json!({ "cause": "declared" }),
        };
        let event = Event {
            id: None,
            run_id: before.run_id.clone(),
            ts: pdo_kernel::clock::now_iso(),
            kind: EventKind::NodeAwaitingUser,
            node_id: Some(node_id.to_string()),
            iter: Some(iter),
            payload: Some(payload),
        };
        if let Err(e) = append_event(self, &event).await {
            warn!(
                "run {}: {node_id} iter {iter} not waiting again: {e:#}",
                before.run_id
            );
        }
    }
}
