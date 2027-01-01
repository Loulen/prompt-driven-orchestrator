//! Ask the live Agent de support of an Actor a question.

use pdo_kernel::authorization::authorize;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tokio::time::Instant;
use tracing::info;

use super::live::Live;
use super::{Support, SupportError};
use crate::domain::names::support_session_name_of;
use crate::domain::support::question_text;

pub use crate::domain::hosted_target::ASK;

impl Support {
    /// Type `question` into the live agent of `actor` and submit it, as the
    /// person would: one paste, then Enter, never prefixed as the runtime's.
    /// One that starts, or comes back, is asked once it reads its input; when
    /// it does not, the question is refused and nothing was typed. Set aside,
    /// it resumes its conversation on a Runner and reads the question first.
    /// The Operation `session` × `ask` on its session. Answers the session.
    pub async fn ask(&self, actor: &Actor, question: &str) -> Result<String, SupportError> {
        let session = self.may_ask(actor)?;
        let question = question_text(question).ok_or(SupportError::EmptyQuestion)?;
        let deadline = Instant::now() + self.patience.reads_within;
        loop {
            let live = self.live(&session).ok_or(SupportError::NotOpen)?;
            if live.is_preparing() {
                return Err(SupportError::Preparing);
            }
            let asked = if live.is_set_aside() {
                self.resume_with(actor, &session, &live, Some(question))
                    .await?
            } else {
                self.type_question(actor, &session, question).await?
            };
            if asked {
                break;
            }
            if Instant::now() >= deadline {
                return Err(SupportError::NotReading);
            }
            tokio::time::sleep(self.patience.look_every).await;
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

    /// Resume `live`, set aside, `question` its first message; `false` when
    /// another gesture brought it back meanwhile: nothing was given to it.
    async fn resume_with(
        &self,
        actor: &Actor,
        session: &str,
        live: &Live,
        question: Option<&str>,
    ) -> Result<bool, SupportError> {
        let resumed = self.sessions.runs.resume(&live.run_id, actor, question);
        let Err(refusal) = resumed.await else {
            info!("Support agent {session}, set aside, resumes");
            return Ok(true);
        };
        let now = self.live(session).ok_or(SupportError::NotOpen)?;
        if now.is_set_aside() {
            return Err(SupportError::NotResumed(refusal.message));
        }
        Ok(false)
    }
}
