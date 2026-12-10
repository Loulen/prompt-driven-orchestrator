//! An answer to a node whose Run was set aside (ADR-0133): no session holds
//! it, so the answer is kept and asks for the Reprise of its Run instead.

use serde::Serialize;
use ts_rs::TS;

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
