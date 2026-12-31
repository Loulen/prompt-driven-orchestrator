//! Whether the agent of a Session hébergée goes back into its conversation
//! when it is relaunched.

use super::hosted::HostedRecord;

/// How an agent session relaunches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Relaunch {
    /// Back into the conversation pinned at its last launch, by its identity.
    Resume { conversation_id: String },
    /// A new conversation, pinned to this identity when the harness pins
    /// one: the extensions' text and the initial prompt are read again.
    Fresh { conversation_id: Option<String> },
}

/// What a relaunch knows of the harness it relaunches on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelaunchHarness<'a> {
    pub name: &'a str,
    /// It re-enters a conversation by its identity.
    pub resumes_by_id: bool,
    /// It pins a conversation's identity at launch.
    pins: bool,
}

impl<'a> RelaunchHarness<'a> {
    pub fn new(name: &'a str, resumes_by_id: bool, pins: bool) -> Self {
        Self {
            name,
            resumes_by_id,
            pins,
        }
    }
}

/// How the agent session `record` relaunches on `harness`: it resumes its
/// conversation when one was pinned on that same harness (a record that does
/// not name its harness was launched on it), the harness re-enters a
/// conversation by its identity, and that conversation was written
/// (`written`: `Some(false)` when the core saw it was not, an agent nobody
/// spoke to; `None` when it cannot tell). Otherwise a new conversation
/// starts, pinned to `new_id` when the harness pins one. Never a blind
/// continue: in a folder shared with others, it could pick someone else's
/// conversation.
pub fn relaunch_of(
    record: &HostedRecord,
    harness: RelaunchHarness<'_>,
    written: Option<bool>,
    new_id: impl FnOnce() -> String,
) -> Relaunch {
    let same_harness = record.harness.as_deref().is_none_or(|h| h == harness.name);
    match &record.conversation_id {
        Some(id) if harness.resumes_by_id && same_harness && written != Some(false) => {
            Relaunch::Resume {
                conversation_id: id.clone(),
            }
        }
        _ => Relaunch::Fresh {
            conversation_id: harness.pins.then(new_id),
        },
    }
}
