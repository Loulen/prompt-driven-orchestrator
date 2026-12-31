//! What opened a Run de session, as people read it: in the Runs list, on its
//! page and in the Stats.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::SessionRun;

/// What opened a Run de session, as its extension said it. The core names
/// none itself: a session opened without an origin reads as its extension's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SessionOpener {
    /// The extension that opened it, by its id.
    pub extension: String,
    /// What it was opened from: the extension's word, else its id.
    pub kind: String,
    /// Which one, when the extension named it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    /// Where it is, as a deep link of the interface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub link: Option<String>,
}

impl SessionOpener {
    /// What opened `session`.
    pub fn of(session: &SessionRun) -> Self {
        let extension = session.extension.clone();
        match &session.open.origin {
            None => Self {
                kind: extension.clone(),
                extension,
                name: None,
                link: None,
            },
            Some(origin) => Self {
                extension,
                kind: origin.kind.trim().to_string(),
                name: origin.name.as_deref().map(|n| n.trim().to_string()),
                link: origin.link.clone(),
            },
        }
    }

    /// What opened the session a `RunStarted` payload opens; `None` for any
    /// other Run.
    pub fn of_started(payload: &serde_json::Value) -> Option<Self> {
        SessionRun::of_started(payload).map(|session| Self::of(&session))
    }
}

/// A Run's session on the wire: what opened it, and nothing else. Its
/// configuration, its folder and its state are its session's to say, so
/// nothing is read back.
pub(crate) mod wire {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::{SessionOpener, SessionRun};

    type Session = Option<Box<SessionRun>>;

    pub fn serialize<S: Serializer>(session: &Session, to: S) -> Result<S::Ok, S::Error> {
        session.as_deref().map(SessionOpener::of).serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Session, D::Error> {
        serde::de::IgnoredAny::deserialize(from).map(|_| None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdo_extension_api::{OpenSession, SessionOrigin};

    #[test]
    fn it_reads_as_its_extension_says_else_as_the_extension() {
        let opened = |open: OpenSession| SessionOpener::of(&SessionRun::new("test", &open, None));
        assert_eq!(
            opened(OpenSession::agent("k")),
            SessionOpener {
                extension: "test".into(),
                kind: "test".into(),
                name: None,
                link: None,
            }
        );
        let origin = SessionOrigin::new(" Board ")
            .named("Sprint")
            .at("#/ext/test/1");
        assert_eq!(
            opened(OpenSession::agent("k").opened_from(origin)),
            SessionOpener {
                extension: "test".into(),
                kind: "Board".into(),
                name: Some("Sprint".into()),
                link: Some("#/ext/test/1".into()),
            }
        );
    }

    #[test]
    fn a_run_that_opens_no_session_has_none() {
        let payload = serde_json::json!({ "pipeline_name": "p" });
        assert_eq!(SessionOpener::of_started(&payload), None);
    }
}
