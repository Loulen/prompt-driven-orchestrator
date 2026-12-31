//! A node **requests** a Secret confié (CONTEXT.md, `pdo secret request`): its
//! agent waits as for a question, until a person gives the secret, by the card
//! or on the command line, or refuses it. The agent is then told its name, in
//! its session or, its Run set aside, as it resumes.

use std::sync::Arc;

use axum::response::Response;
use pdo_kernel::authorization::Denied;
use pdo_kernel::Actor;
use pdo_session::domain::declared_wait::WaitRefusal;
use pdo_session::domain::names::node_session_name;
use pdo_session::domain::secret_request::request_payload;
use pdo_workspace::domain::declared_env::secret_name_refusal;
use tracing::warn;

use crate::application::events::{append_event, load_projected, reload_run_state};
use crate::application::gesture;
use crate::application::operations::on_node;
use crate::application::set_aside::resume::ResumeCause;
use crate::application::set_aside::turn_of;
use crate::domain::event::{Event, EventKind};
use crate::domain::projection::{SOURCE_SECRET_GIVEN, SOURCE_SECRET_REFUSED};
use crate::domain::secret_request::{awaits, given_message, refused_message};
use crate::Runs;

/// What a request did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requested {
    /// The Run has the secret already: nothing to wait for.
    Given,
    /// The node waits for it.
    Waits,
}

/// Why a secret is not requested, or its request not refused.
pub enum RequestRefusal {
    Denied(Denied),
    /// No such Run, or its log cannot be read: that answer.
    Unread(Box<Response>),
    /// The name cannot be one.
    Invalid(String),
    /// The node cannot wait: why, and its iteration.
    Wait(WaitRefusal, i64),
    /// The node waits for that other secret already.
    WaitsForAnother(String),
    /// The node does not wait for this secret.
    NotRequested,
}

fn node_event(kind: EventKind, run_id: &str, node_id: &str, iter: i64) -> Event {
    Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind,
        node_id: Some(node_id.to_string()),
        iter: Some(iter),
        payload: None,
    }
}

impl Runs {
    /// The agent of `node_id` (`iter`, its current iteration when absent)
    /// requests the secret `name`.
    pub async fn request_secret(
        &self,
        actor: &Actor,
        run_id: &str,
        node_id: &str,
        iter: Option<i64>,
        name: &str,
    ) -> Result<Requested, RequestRefusal> {
        self.authorize(actor, &on_node("wait_user", run_id, node_id))
            .await
            .map_err(RequestRefusal::Denied)?;
        if let Some(refusal) = secret_name_refusal(name) {
            return Err(RequestRefusal::Invalid(refusal));
        }
        // One given meanwhile answers this request, or finds it open.
        let _alone = self.secret_locks.of(run_id).write_owned().await;
        let (_, run) = load_projected(self, run_id)
            .await
            .map_err(RequestRefusal::Unread)?;
        let current = run.nodes.get(node_id).map_or(1, |node| node.iter);
        let iter = iter.unwrap_or(current);
        if run.status.is_live() && run.secrets.has(name) {
            return Ok(Requested::Given);
        }
        if let Some(open) = run.secrets.open_request(node_id, iter) {
            if open.name != name {
                return Err(RequestRefusal::WaitsForAnother(open.name.clone()));
            }
        }
        self.waits
            .on_secret_requested(run_id, node_id, iter, name)
            .await
            .map_err(|refusal| RequestRefusal::Wait(refusal, iter))?;
        Ok(Requested::Waits)
    }

    /// `actor`, who can answer `node_id`, refuses the secret `name` it waits
    /// for: its agent goes on without it.
    pub async fn refuse_secret(
        self: &Arc<Self>,
        actor: &Actor,
        run_id: &str,
        node_id: &str,
        name: &str,
    ) -> Result<(), RequestRefusal> {
        self.authorize(actor, &on_node("send_text", run_id, node_id))
            .await
            .map_err(RequestRefusal::Denied)?;
        let (_, run) = load_projected(self, run_id)
            .await
            .map_err(RequestRefusal::Unread)?;
        let laps = run.nodes.get(node_id).map(|node| node.awaiting_laps());
        let mut laps = laps.unwrap_or_default();
        laps.retain(|iter| {
            let open = run.secrets.open_request(node_id, *iter);
            open.is_some_and(|request| request.name == name)
        });
        if laps.is_empty() {
            return Err(RequestRefusal::NotRequested);
        }
        // The Run does not get it: every item of a collection that asked for it
        // is told.
        for iter in laps {
            self.tell(actor, run_id, node_id, iter, name).await;
        }
        Ok(())
    }

    /// The secret `name` was given to `run_id`: every node that waits for it
    /// resumes.
    pub(super) async fn tell_all(self: &Arc<Self>, actor: &Actor, run_id: &str, name: &str) {
        let Some((_, run)) = reload_run_state(self, run_id).await else {
            return;
        };
        for (node_id, node) in &run.nodes {
            for iter in node.awaiting_laps() {
                if awaits(node, iter, name) {
                    self.tell(actor, run_id, node_id, iter, name).await;
                }
            }
        }
    }

    /// End the wait of `(node_id, iter)` for the secret `name` and tell its
    /// agent: given when the Run has it, refused otherwise.
    async fn tell(
        self: &Arc<Self>,
        actor: &Actor,
        run_id: &str,
        node_id: &str,
        iter: i64,
        name: &str,
    ) {
        // Twice at most: a Run set aside may be back before its Reprise is
        // asked.
        for _ in 0..2 {
            // No Mise de côté stops the session that is told.
            let turn = turn_of(run_id);
            let held = turn.lock().await;
            let Some((_, run)) = reload_run_state(self, run_id).await else {
                return;
            };
            let waiting = run.nodes.get(node_id).filter(|n| awaits(n, iter, name));
            let Some(node) = waiting else { return };
            let (source, message) = match run.secrets.has(name) {
                true => (SOURCE_SECRET_GIVEN, given_message(name)),
                false => (SOURCE_SECRET_REFUSED, refused_message(name)),
            };
            if !node.set_aside {
                let mut resumed = node_event(EventKind::NodeResumed, run_id, node_id, iter);
                resumed.payload = Some(serde_json::json!({ "source": source }));
                if let Err(e) = gesture::by(actor, run_id, append_event(self, &resumed)).await {
                    warn!("run {run_id}: {node_id} iter {iter} still waits for {name}: {e:#}");
                    return;
                }
                let session = node_session_name(run_id, node_id, iter);
                self.runner().send_message(&session, &message);
                return;
            }
            drop(held);
            let cause = ResumeCause::Secret {
                source,
                node_id: node_id.to_string(),
                iter,
                name: name.to_string(),
            };
            let asked = Box::pin(self.ask_resume(run_id, cause));
            match gesture::by(actor, run_id, asked).await {
                Ok(None) => {}
                Ok(Some(_)) => return,
                Err(e) => {
                    warn!("run {run_id}: its Reprise for the secret {name} was not asked: {e}");
                    return;
                }
            }
        }
    }

    /// The session of `(node_id, iter)` lived on through the loss of its
    /// Runner: it waits again for the secret it requested, still open.
    pub(crate) async fn waits_for_its_secret_again(&self, run_id: &str, node_id: &str, iter: i64) {
        let Some((_, run)) = reload_run_state(self, run_id).await else {
            return;
        };
        let Some(request) = run.secrets.open_request(node_id, iter) else {
            return;
        };
        let mut waits = node_event(EventKind::NodeAwaitingUser, run_id, node_id, iter);
        waits.payload = Some(request_payload(&request.name));
        if let Err(e) = append_event(self, &waits).await {
            warn!("run {run_id}: {node_id} iter {iter} not waiting again: {e:#}");
        }
    }
}
