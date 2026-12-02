//! Where a Run runs (CORE-388): the Runner an extension provides it is
//! assigned to, as its last `RunAssigned` says.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The Affectation of a Run. Both absent: the Runner embedded in the daemon
/// (every Run without a provider, and every journal written before
/// Affectations existed).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RunAffectation {
    /// The provider's name of the Runner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub runner: Option<String>,
    /// How the provider names that Runner to people (API 0.41
    /// `RunnerProvider::runner_name`); absent from a journal written before
    /// it: the Runner reads as its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub runner_name: Option<String>,
    /// Where that Runner cloned the Run (its workspace root).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub runner_workspace: Option<String>,
}
