//! Close the Agent de support of an Actor.

use pdo_kernel::authorization::authorize;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::info;

use super::{Support, SupportError};
use crate::domain::names::support_session_name_of;
use crate::domain::support_idle::SupportChange;

impl Support {
    /// End the agent of `actor`, in whatever state it is: the Operation
    /// `session` × `delete` on its session. Its record forgets the agent and
    /// keeps the Actor's last choice and question; every tab of the Actor
    /// hears it closed. Whether an agent was open; closing none is no error.
    pub async fn close(&self, actor: &Actor) -> Result<bool, SupportError> {
        let session = support_session_name_of(actor);
        let operation = Operation::new(ResourceKind::Session, Verb::Delete).on(session.clone());
        authorize(self.host.as_ref(), actor, &operation).map_err(SupportError::Refused)?;
        // A harness that exited on its own since the last pass of the watch
        // left its clock: its end is told all the same.
        let watched = self.watched().contains_key(&session);
        let existed = self.end(&session, Some(actor)).await?;
        if existed || watched {
            info!("Closed support agent {session}");
            self.tell(&session, SupportChange::Closed { idle: false });
        }
        Ok(existed)
    }

    /// End the agent `session`, for `actor`, or for the daemon itself: its
    /// Run, its clock, the agent its record names. Whether it was alive.
    pub(super) async fn end(
        &self,
        session: &str,
        actor: Option<&Actor>,
    ) -> Result<bool, SupportError> {
        let live = self.live(session);
        if let Some(live) = &live {
            let ended = self.sessions.runs.terminate(&live.run_id, actor).await;
            ended.map_err(|refusal| SupportError::Failed(refusal.message))?;
        }
        self.watched().remove(session);
        self.remember(session, |record| {
            record.agent = None;
            record.aside_after_secs = None;
        });
        Ok(live.is_some())
    }
}
