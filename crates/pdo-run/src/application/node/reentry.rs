//! Which Tentative a resumed session enters, and what the `NodeStarted` that
//! enters it carries (ADR-0050 §2).

use crate::application::node::resumed_launch::ResumedLaunch;
use crate::domain::event;

/// Which Tentative a resumed session runs (ADR-0050 §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reentry {
    /// The Tentative it resumes, keeping its attempt: a resume in place, or
    /// on another Runner after a Mise de côté.
    SameTentative,
    /// A new Tentative of the iteration: a node resumed after the loss of its
    /// Runner (« Relaunch node », ADR-0133), or whose interruption left its
    /// session alive (CORE-763). The Runner stops the sessions of the earlier
    /// Tentatives before resuming, so a session an earlier one left alive (a
    /// Runner only presumed lost) is never adopted.
    NewTentative,
    /// The Tentative whose session lived on, on a provided Runner back
    /// (CORE-502): its attempt kept, its `NodeStarted` marked `back`, so its
    /// clock runs on from its first start.
    SessionBack,
}

impl Reentry {
    /// A new Tentative when the resume may find an earlier session alive, on
    /// the Runner its Run left or in place (ADR-0050 §2), else the same.
    pub fn replacing_a_session(may_live: bool) -> Self {
        if may_live {
            Self::NewTentative
        } else {
            Self::SameTentative
        }
    }

    /// The key of the Tentative of `(node_id, iter)` it enters, in a Run whose
    /// log is `events` before it does.
    pub(crate) fn key(
        self,
        events: &[event::Event],
        run_id: &str,
        node_id: &str,
        iter: i64,
    ) -> pdo_runner::AttemptKey {
        match self {
            Self::SameTentative | Self::SessionBack => {
                crate::domain::attempt::current_key(events, run_id, node_id, iter)
            }
            Self::NewTentative => {
                let attempt = crate::domain::attempt::next_attempt(events, node_id, iter);
                pdo_runner::AttemptKey::new(run_id, node_id, iter, attempt)
            }
        }
    }
}

/// The payload of the `NodeStarted` that enters a Tentative again, from the
/// one it carries over. `back` says how that one was entered: only a session
/// back is marked with it, whatever the start it carries over says.
pub(crate) fn reentered_payload(
    carried: Option<serde_json::Value>,
    reentry: Reentry,
    attempt: u32,
    launch: Option<&ResumedLaunch>,
) -> Option<serde_json::Value> {
    let mut fields = match carried {
        Some(serde_json::Value::Object(map)) => map,
        other if reentry == Reentry::SameTentative => return other,
        _ => serde_json::Map::new(),
    };
    fields.remove(event::BACK);
    match reentry {
        Reentry::SameTentative => {}
        Reentry::SessionBack => {
            fields.insert(event::BACK.into(), true.into());
        }
        Reentry::NewTentative => {
            fields.insert("attempt".into(), attempt.into());
            if let Some(launch) = launch {
                launch.freeze_config_dir(&mut fields);
            }
        }
    }
    Some(serde_json::Value::Object(fields))
}

#[cfg(test)]
mod tests {
    use super::{reentered_payload, Reentry};
    use serde_json::json;

    #[test]
    fn only_a_resume_that_replaces_a_session_opens_a_new_tentative() {
        assert_eq!(Reentry::replacing_a_session(true), Reentry::NewTentative);
        assert_eq!(Reentry::replacing_a_session(false), Reentry::SameTentative);
    }

    #[test]
    fn only_a_session_back_is_marked_back() {
        let entered = |reentry, attempt| {
            let carried = json!({ "session_id": "s", "attempt": 1, "back": true });
            reentered_payload(Some(carried), reentry, attempt, None).unwrap()
        };
        assert_eq!(
            entered(Reentry::SameTentative, 1),
            json!({ "session_id": "s", "attempt": 1 })
        );
        assert_eq!(
            entered(Reentry::NewTentative, 2),
            json!({ "session_id": "s", "attempt": 2 })
        );
        assert_eq!(
            entered(Reentry::SessionBack, 1),
            json!({ "session_id": "s", "attempt": 1, "back": true })
        );
    }
}
