//! Where a Run runs (CORE-388): the Runner an extension provides it is
//! assigned to, as its last `RunAssigned` says.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::domain::event::{Event, EventKind};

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
    /// How long that Runner took to clone the Run, in milliseconds; absent
    /// from a Runner that does not say, and from an older journal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub runner_prepared_in_ms: Option<u64>,
    /// What that clone did with the Dépôt de référence of the Run's
    /// repository (`created`, `fetched`, `recreated`); absent when the Runner
    /// keeps none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub runner_reference: Option<String>,
    /// When a Run that waited for a Runner (API 0.46) left the queue and
    /// started: its execution runs from here, its `started_at` staying the
    /// moment it was created. Absent for a Run that never waited, and for one
    /// that is still waiting or was stopped while it waited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub left_queue_at: Option<String>,
}

/// Whether the Run of `events` waited for a Runner and never left the queue
/// (no `RunAssigned` after its `RunWaitingForRunner`): stopped while waiting,
/// it never had a Runner, and cannot be resumed or reopened in place.
pub fn never_left_queue(events: &[Event]) -> bool {
    let mut waited = false;
    for event in events {
        match event.kind {
            EventKind::RunWaitingForRunner => waited = true,
            EventKind::RunAssigned => waited = false,
            _ => {}
        }
    }
    waited
}
