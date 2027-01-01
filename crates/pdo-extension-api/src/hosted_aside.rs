//! A Session hébergée set aside (contract 1.17): its Run gave its place on a
//! Runner back while its agent waited for a person, and its answer or
//! [`Host::resume_session`](crate::Host::resume_session) brings it back.

use serde::{Deserialize, Serialize};

/// How far the resume of a session set aside went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum HostedAsidePhase {
    /// Nobody asked for its resume yet, or it was refused
    /// ([`HostedSetAside::refusal`]).
    SetAside,
    /// Its resume was asked and no Runner has a place: it goes ahead of the new
    /// Runs. [`HostedSession::waiting`](crate::HostedSession::waiting) says why.
    Waiting,
    /// A Runner took it: its files and its conversation come back there.
    Resuming,
}

/// A Session hébergée set aside: it holds no process and no place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HostedSetAside {
    /// When it was set aside (RFC 3339).
    pub since: String,
    pub phase: HostedAsidePhase,
    /// How people read the Runner it left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner_name: Option<String>,
    /// How people read the Runner it resumes on, while `resuming`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resuming_on: Option<String>,
    /// Whether an answer is kept for its agent: it reads it first when it
    /// resumes. Its text is not told.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answered: bool,
    /// Why its last resume was refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<String>,
}

impl HostedSetAside {
    /// Set aside at `since`, its resume asked by nobody yet.
    pub fn new(since: impl Into<String>) -> Self {
        Self {
            since: since.into(),
            phase: HostedAsidePhase::SetAside,
            runner_name: None,
            resuming_on: None,
            answered: false,
            refusal: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HostedKind, HostedSession};

    #[test]
    fn a_session_says_it_is_set_aside_only_while_it_is() {
        let mut session = HostedSession::new("i", "e", "k", HostedKind::Agent, "/");
        let json = serde_json::to_value(&session).unwrap();
        assert!(json.get("set_aside").is_none(), "{json}");
        let mut aside = HostedSetAside::new("t1");
        aside.runner_name = Some("one".into());
        session.set_aside = Some(aside);
        let json = serde_json::to_value(&session).unwrap();
        assert_eq!(
            json["set_aside"],
            serde_json::json!({ "since": "t1", "phase": "set_aside", "runner_name": "one" })
        );
        assert_eq!(
            serde_json::from_value::<HostedSession>(json).unwrap(),
            session
        );
    }
}
