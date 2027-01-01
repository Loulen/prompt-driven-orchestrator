//! What a session has to do with a Mise de côté (ADR-0133): the verbs asked on
//! a Session hébergée for it, and an answer to a node whose Run was set aside:
//! no session holds it, so the answer is kept and asks for the Reprise of its
//! Run instead.

use serde::Serialize;
use ts_rs::TS;

/// The action of the `session` Operation that brings a Session hébergée back
/// to work: the Enter of a person on its terminal, which lifts its wait, and
/// its resume once set aside.
pub const RESUME: &str = "resume";

/// The action of the `session` Operation that sets a Session hébergée aside.
pub const SET_ASIDE: &str = "set_aside";

/// Where an answer comes from when an extension gave it
/// (`NodeResumed.source`).
pub const EXTENSION_ANSWER: &str = "extension";

/// Where the Reprise an answer asked for stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SetAsideResume {
    /// The iteration of the node the answer is kept for.
    pub iter: i64,
    /// `resuming`, `waiting` (for a Runner), or `set_aside` (refused).
    pub phase: String,
    /// The Runner it resumes on, while `resuming`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub runner_name: Option<String>,
    /// Why the Reprise was refused: the answer is kept all the same.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub refusal: Option<String>,
}
