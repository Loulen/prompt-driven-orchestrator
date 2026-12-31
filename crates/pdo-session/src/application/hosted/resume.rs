//! Resume a Session hébergée set aside: its Run gave its place on a Runner
//! back while its agent waited for a person.

use pdo_extension_api::{HostedRefusal, HostedSession};
use pdo_kernel::Actor;
use tracing::info;

use super::Hosted;
use crate::application::reply::REPLY_MAX_BYTES;

/// The action of the `session` Operation that brings a Session hébergée back
/// to work: the Enter of a person on its terminal, which lifts its wait, and
/// its resume once set aside.
pub const RESUME: &str = "resume";

/// The action of the `session` Operation that sets a Session hébergée aside.
pub const SET_ASIDE: &str = "set_aside";

impl Hosted {
    /// Resume the session `key` of `extension`, set aside, on behalf of
    /// `actor`: the Operation `session` × `resume` on it, in its Projet, then
    /// its Run asks for a Runner. `answer`, unless blank, is kept until its
    /// agent reads it.
    pub async fn resume_aside(
        &self,
        extension: &str,
        actor: &Actor,
        key: &str,
        answer: Option<&str>,
    ) -> Result<HostedSession, HostedRefusal> {
        let answer = answer.filter(|text| !text.trim().is_empty());
        if answer.is_some_and(|text| text.len() > REPLY_MAX_BYTES) {
            return Err(HostedRefusal::new(
                400,
                format!("an answer is at most {REPLY_MAX_BYTES} bytes"),
            ));
        }
        let record = self.recorded(extension, key)?;
        self.authorize(actor, RESUME, &record)?;
        let run = record.run.as_ref().filter(|_| record.is_set_aside());
        let Some(run) = run else {
            return Err(HostedRefusal::new(
                409,
                format!("the hosted session `{key}` is not set aside"),
            ));
        };
        self.runs.resume(&run.run_id, actor, answer).await?;
        info!("Resumed hosted session {}, set aside", record.id());
        self.standing(record.id())
    }
}
