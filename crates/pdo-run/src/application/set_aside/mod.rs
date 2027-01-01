//! The **Mise de côté** of a Run on a provided Runner (ADR-0133): its Point
//! de reprise pushed, its conversations completed in the daemon's mirror,
//! its sessions (its nodes', its Pipeline Manager's) stopped, its
//! Affectation given back. Its nodes still wait for a person, marked set
//! aside. A person (`pdo run set-aside`, its route) or a Runner provider
//! (`Host::set_aside_run`) asks for it; the core decides it alone only for an
//! idle Agent de support ([`session_run`](crate::application::session_run)).
//!
//! Its **Reprise** is in [`resume`]; the Runs that wait for a Runner to
//! resume go ahead of the new Runs ([`queue`]).

mod back;
mod drain;
mod gesture;
mod queue;
mod relaunch;
pub mod resume;

pub use queue::{resume_ranks, resumes_in_order};

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use pdo_extension_api::{
    SetAsideRefusal, SetAsideRequest, SET_ASIDE_FAILED, SET_ASIDE_MAX_TURN_DELAY,
    SET_ASIDE_NODE_WORKING, SET_ASIDE_RUN_NOT_FOUND, SET_ASIDE_TURN_NOT_ENDED,
};
use tracing::{info, warn};

use crate::application::events::{emit_run_event, load_events};
use crate::application::node::launch::{
    find_launch_harness, find_launch_session_id, find_node_type,
};
use crate::domain::event::{Event, EventKind};
use crate::domain::recovery::Conversation;
use crate::domain::set_aside::{
    check_with, live_nodes, named, no_conversation, AsideNode, Asking, LiveNode, SessionFacts,
};
use crate::domain::{
    projection,
    state::{NodeStatus, RunState},
};
use crate::Runs;

/// How often a Mise de côté with a delay looks whether the nodes at work
/// ended their turn.
const TURN_POLL: Duration = Duration::from_millis(500);

/// One Mise de côté or Reprise of a Run at a time.
static TURNS: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(Default::default);

pub fn turn_of(run_id: &str) -> Arc<tokio::sync::Mutex<()>> {
    let mut turns = TURNS.lock().unwrap_or_else(|e| e.into_inner());
    turns.entry(run_id.to_string()).or_default().clone()
}

/// A Run set aside: the nodes that wait set aside, and the Runner it left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetAsideDone {
    pub nodes: Vec<String>,
    pub runner_name: Option<String>,
    /// The nodes cut at work at the deadline of a Drain (ADR-0133).
    pub cut: Vec<String>,
}

impl Runs {
    /// Set the Run of `request` aside, or say why not
    /// ([`SetAsideRefusal`]). A node at work refuses at once, or is waited
    /// for up to `request.turn_delay` to end its turn.
    pub async fn set_aside(
        self: &Arc<Self>,
        request: &SetAsideRequest,
    ) -> Result<SetAsideDone, SetAsideRefusal> {
        self.set_aside_with(request, false).await
    }

    /// [`Self::set_aside`]; `cutting` (a Drain, ADR-0133): a node still at
    /// work when the delay runs out is cut and set aside with the others.
    pub(crate) async fn set_aside_with(
        self: &Arc<Self>,
        request: &SetAsideRequest,
        cutting: bool,
    ) -> Result<SetAsideDone, SetAsideRefusal> {
        let run_id = request.run_id.as_str();
        let deadline = request
            .turn_delay
            .map(|delay| Instant::now() + delay.min(SET_ASIDE_MAX_TURN_DELAY));
        let mut cut = false;
        let asking = |cut: bool| match (cutting, cut) {
            (false, _) => Asking::Person,
            (true, false) => Asking::Drain,
            (true, true) => Asking::DrainCutting,
        };
        let (events, run_state, nodes) = loop {
            let (events, run_state) = self.projected_for_set_aside(run_id).await?;
            let live = self.live_nodes_of(&events, &run_state).await;
            match check_with(
                &run_state,
                self.runners().runner_of(run_id).is_some(),
                &live,
                asking(cut),
            ) {
                Ok(nodes) => break (events, run_state, nodes),
                Err(refusal) if refusal.code == SET_ASIDE_NODE_WORKING => match deadline {
                    Some(deadline) if Instant::now() < deadline => {
                        tokio::time::sleep(TURN_POLL).await;
                    }
                    // A Drain: its nodes at work are cut now.
                    Some(_) if cutting && !cut => cut = true,
                    Some(_) => {
                        return Err(SetAsideRefusal::new(
                            SET_ASIDE_TURN_NOT_ENDED,
                            format!("{}, still at the end of the delay", refusal.reason),
                        ))
                    }
                    None => return Err(refusal),
                },
                Err(refusal) => return Err(refusal),
            }
        };
        // Its turn taken once its nodes wait: an answer or a Reprise meanwhile
        // is not held up by the delay (the check below sees what they did).
        let turn = turn_of(run_id);
        let _turn = turn.lock().await;
        // Its state first: a refusal past here leaves its sessions running.
        for AsideNode { node_id, iter, .. } in &nodes {
            let pushed = crate::application::resume_point::push_now(
                self, &events, &run_state, node_id, *iter,
            )
            .await;
            match pushed {
                Ok(commit) => info!(
                    "run {run_id}: {node_id}'s Point de reprise {} before it is set aside",
                    commit.as_deref().unwrap_or("(none kept)")
                ),
                Err(e) => {
                    return Err(SetAsideRefusal::new(
                        SET_ASIDE_FAILED,
                        format!(
                            "the Point de reprise of {} was not pushed: {e:#}",
                            named(node_id)
                        ),
                    )
                    .on_node(node_id))
                }
            }
            let conversation = crate::application::commands::conversation_on_disk(
                self, &events, &run_state, node_id, *iter,
            );
            if conversation != Conversation::OnDisk {
                return Err(no_conversation(node_id));
            }
        }
        if nodes.is_empty() {
            self.carry_last_done(&events, &run_state).await?;
        }
        // An answer that came while the Point de reprise was pushed resumed
        // a node: it is at work again, the Run stays on its Runner.
        let (fresh_events, fresh) = self.projected_for_set_aside(run_id).await?;
        let still = check_with(
            &fresh,
            self.runners().runner_of(run_id).is_some(),
            &self.live_nodes_of(&fresh_events, &fresh).await,
            asking(cut),
        )?;
        // Compared by node: a background work that ended meanwhile changes
        // whether a Drain cuts its node, not which nodes are set aside.
        let ids = |nodes: &[AsideNode]| -> Vec<(String, i64)> {
            nodes.iter().map(|n| (n.node_id.clone(), n.iter)).collect()
        };
        if ids(&still) != ids(&nodes) {
            return Err(SetAsideRefusal::new(
                SET_ASIDE_NODE_WORKING,
                "a node was answered while the Run was being set aside",
            ));
        }
        let runner = self.runners().runner_of(run_id);
        let runner_name = runner.as_ref().map(|r| self.runners().name_of(r));
        // Marked first: the liveness sweep never reads the stopped sessions
        // as dead ones.
        emit_run_event(
            self,
            run_id,
            EventKind::RunSetAside,
            Some(serde_json::json!({
                "runner": runner.as_ref().map(|r| r.as_str()),
                "runner_name": runner_name,
                "nodes": nodes
                    .iter()
                    .map(|node| match node.cut {
                        true => serde_json::json!({
                            "node_id": node.node_id, "iter": node.iter, "cut": true,
                        }),
                        false => serde_json::json!({ "node_id": node.node_id, "iter": node.iter }),
                    })
                    .collect::<Vec<_>>(),
            })),
        )
        .await;
        let stopped: Vec<(String, i64)> = nodes
            .iter()
            .map(|node| (node.node_id.clone(), node.iter))
            .collect();
        self.stop_sessions(&run_state, &stopped).await;
        // Its workspace stays on the Runner it left, for a Reprise there
        // (ADR-0136: that Runner keeps it).
        if let Some(runner) = &runner {
            self.runners().set_aside_from(run_id, runner);
        }
        // Its place given back: its provider told, the waiting Runs asked.
        let (runners, run) = (self.runners().clone(), run_id.to_string());
        if let Err(e) = tokio::task::spawn_blocking(move || runners.forget(&run)).await {
            warn!("run {run_id}: its Affectation was not given back: {e}");
        }
        info!(
            "run {run_id}: set aside from Runner `{}` ({} node(s) wait set aside)",
            runner_name.as_deref().unwrap_or("?"),
            nodes.len()
        );
        let walker = self.clone();
        tokio::spawn(async move { walker.walk_waiting_runs().await });
        Ok(SetAsideDone {
            cut: nodes
                .iter()
                .filter(|node| node.cut)
                .map(|node| node.node_id.clone())
                .collect(),
            nodes: nodes.into_iter().map(|node| node.node_id).collect(),
            runner_name,
        })
    }

    async fn projected_for_set_aside(
        &self,
        run_id: &str,
    ) -> Result<(Vec<Event>, RunState), SetAsideRefusal> {
        let not_found = |why: String| SetAsideRefusal::new(SET_ASIDE_FAILED, why);
        let events = load_events(self, run_id)
            .await
            .map_err(|e| not_found(format!("the Run's journal could not be read: {e:#}")))?;
        let run_state = projection::project(&events).ok_or_else(|| {
            SetAsideRefusal::new(SET_ASIDE_RUN_NOT_FOUND, format!("run {run_id} not found"))
        })?;
        Ok((events, run_state))
    }

    /// The nodes of `run_state` that hold a session, and whether each one
    /// resumes: not a `script`, its frozen harness resumes by identity, its
    /// session has one; and whether a waiting one's agent still has
    /// background work open (CORE-532), read in its transcript off the
    /// runtime's workers.
    async fn live_nodes_of(
        self: &Arc<Self>,
        events: &[Event],
        run_state: &RunState,
    ) -> Vec<LiveNode> {
        let open = self.background_work_open_of(events, run_state).await;
        let descriptors = pdo_harness::adapters::descriptor_file::load(&self.runner().host_home());
        live_nodes(run_state, |node_id, iter, _| {
            let script = find_node_type(run_state, node_id) == Some("script");
            let resumes = find_launch_session_id(events, node_id, iter).is_some()
                && match find_launch_harness(events, node_id, iter) {
                    Some(name) => descriptors.resolve(&name).is_some_and(|d| {
                        // The agent of a session is only resumed by identity.
                        let by_id = run_state.session.is_none() || !d.resume_by_id.is_empty();
                        d.can_resume() && by_id
                    }),
                    None => true,
                };
            SessionFacts {
                script,
                resumes,
                background_open: open.contains(&(node_id.to_string(), iter)),
            }
        })
    }

    /// The waiting nodes of `run_state` whose agent still has background work
    /// open. A node at work is refused anyway: only a waiting one is read.
    async fn background_work_open_of(
        self: &Arc<Self>,
        events: &[Event],
        run_state: &RunState,
    ) -> HashSet<(String, i64)> {
        let waiting: Vec<(String, i64)> = run_state
            .laps_at_work()
            .into_iter()
            .filter(|lap| lap.status == NodeStatus::AwaitingUser)
            .map(|lap| (lap.node_id, lap.iter))
            .collect();
        if waiting.is_empty() {
            return HashSet::new();
        }
        let (runs, events, run_state) = (self.clone(), events.to_vec(), run_state.clone());
        tokio::task::spawn_blocking(move || {
            let run_id = run_state.run_id.clone();
            match crate::application::node::transcript::RunTranscripts::of(&runs, events, run_state)
            {
                Ok(transcripts) => waiting
                    .into_iter()
                    .filter(|(node_id, iter)| transcripts.background_work_open(node_id, *iter))
                    .collect(),
                Err(e) => {
                    warn!("run {run_id}: its transcripts are not read: {e}");
                    HashSet::new()
                }
            }
        })
        .await
        .unwrap_or_default()
    }

    /// Stop the sessions of the Run set aside: each node's (its last screen
    /// kept), and its Pipeline Manager's.
    async fn stop_sessions(&self, run_state: &RunState, nodes: &[(String, i64)]) {
        let run_id = run_state.run_id.as_str();
        let run_dir = crate::application::paths::run_dir(self, run_state);
        for (node_id, iter) in nodes {
            crate::application::node::reap::reap_node_session(
                self, &run_dir, run_id, node_id, *iter, false,
            );
        }
        let manager = pdo_session::domain::names::manager_session_name(run_id);
        if self.runner().session_alive(&manager) {
            emit_run_event(self, run_id, EventKind::ManagerStopped, None).await;
            self.runner().kill_session(&manager);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_has_one_turn_for_its_mise_de_cote_and_its_reprise() {
        assert!(Arc::ptr_eq(&turn_of("r"), &turn_of("r")));
        assert!(!Arc::ptr_eq(&turn_of("r"), &turn_of("s")));
    }
}
