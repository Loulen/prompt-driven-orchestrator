//! Ask the live Agent de support of an Actor a question.

use pdo_kernel::authorization::authorize;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::{info, warn};

use super::live::Live;
use super::{Support, SupportError};
use crate::domain::names::{support_session_name_of, HOSTED_NODE};
use crate::domain::support::question_text;

pub use crate::domain::hosted_target::ASK;

impl Support {
    /// Type `question` into the live agent of `actor` and submit it, as the
    /// person would: one paste, then Enter, never prefixed as the runtime's.
    /// Set aside, it resumes its conversation on a Runner and reads the
    /// question first. The Operation `session` × `ask` on its session. Answers
    /// the session.
    pub async fn ask(&self, actor: &Actor, question: &str) -> Result<String, SupportError> {
        let session = self.may_ask(actor)?;
        let question = question_text(question).ok_or(SupportError::EmptyQuestion)?;
        let live = self.live(&session).ok_or(SupportError::NotOpen)?;
        // No Mise de côté stops it between the check and the paste.
        let turn = self.sessions.waits.hold_turn(&live.run_id).await;
        let live = self.live(&session).ok_or(SupportError::NotOpen)?;
        if live.is_preparing() {
            return Err(SupportError::Preparing);
        }
        if live.is_set_aside() {
            drop(turn);
            self.resume_with(actor, &session, &live, Some(question))
                .await?;
        } else {
            self.type_question(actor, &live, question).await?;
        }
        self.remember(&session, |record| {
            record.last_question = Some(question.to_string());
        });
        // A question is its person's input: the agent's clock starts over.
        self.input(&session);
        Ok(session)
    }

    /// Resume the agent of `actor`, set aside, without a question: an input
    /// from its person, so the Operation `session` × `ask` on its session. One
    /// that is not set aside is left as it is.
    pub async fn resume(&self, actor: &Actor) -> Result<String, SupportError> {
        let session = self.may_ask(actor)?;
        let live = self.live(&session).ok_or(SupportError::NotOpen)?;
        if live.is_set_aside() {
            self.resume_with(actor, &session, &live, None).await?;
        }
        self.input(&session);
        Ok(session)
    }

    /// The Operation `session` × `ask` on the session of `actor`, which it
    /// answers.
    pub(super) fn may_ask(&self, actor: &Actor) -> Result<String, SupportError> {
        let session = support_session_name_of(actor);
        let operation =
            Operation::new(ResourceKind::Session, Verb::Action(ASK.into())).on(session.clone());
        authorize(self.host.as_ref(), actor, &operation).map_err(SupportError::Refused)?;
        Ok(session)
    }

    async fn resume_with(
        &self,
        actor: &Actor,
        session: &str,
        live: &Live,
        question: Option<&str>,
    ) -> Result<(), SupportError> {
        let resumed = self.sessions.runs.resume(&live.run_id, actor, question);
        resumed
            .await
            .map_err(|refusal| SupportError::NotResumed(refusal.message))?;
        info!("Support agent {session}, set aside, resumes");
        Ok(())
    }

    /// Paste `question` into the terminal of `live`, then its Enter: either
    /// refused, the question did not land. The agent then works: it no longer
    /// waits for its person.
    async fn type_question(
        &self,
        actor: &Actor,
        live: &Live,
        question: &str,
    ) -> Result<(), SupportError> {
        let (tmux, terminal) = (self.sessions.tmux.clone(), live.terminal.clone());
        let text = question.to_string();
        let typed = tokio::task::spawn_blocking(move || {
            tmux.paste_without_enter(&terminal, &text) && tmux.press_enter(&terminal)
        });
        if !typed.await.unwrap_or(false) {
            return Err(SupportError::NotDelivered);
        }
        if live.awaits() {
            let payload = serde_json::json!({ "source": "pty_enter", "actor": actor });
            let waits = &self.sessions.waits;
            let resumed = waits.record_resumed(&live.run_id, HOSTED_NODE, 1, payload);
            if let Err(e) = resumed.await {
                warn!("run {}: its wait was not lifted: {e}", live.run_id);
            }
        }
        Ok(())
    }
}
