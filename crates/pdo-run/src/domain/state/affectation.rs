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
    /// A **Run en préparation** (CORE-441): where it is being prepared and
    /// how far. Present while its status is `preparing`, absent once its
    /// Runner holds its workspace or the Run ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preparation: Option<RunPreparation>,
}

/// Where a Run en préparation is prepared, and its phase (CORE-441).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RunPreparation {
    /// The provider's id of the Runner it is prepared on.
    pub runner: String,
    /// How the provider names that Runner to people; its id without one.
    pub runner_name: String,
    pub phase: PreparationPhase,
}

/// How far the preparation of a Run on its Runner went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum PreparationPhase {
    /// Its branch pushed, then cloned on the Runner with its secondary
    /// repositories.
    Cloning,
    /// Cloned; its provisioning rules applied there.
    Provisioning,
}

impl PreparationPhase {
    /// The wire word of the phase (`cloning`, …).
    pub fn word(self) -> &'static str {
        match self {
            PreparationPhase::Cloning => "cloning",
            PreparationPhase::Provisioning => "provisioning",
        }
    }
}

impl RunPreparation {
    /// The preparation a `RunPreparing` payload describes; `None` without a
    /// Runner.
    pub fn of_payload(payload: Option<&serde_json::Value>) -> Option<Self> {
        let payload = payload?;
        let runner = payload.get("runner")?.as_str()?.to_string();
        let runner_name = payload
            .get("runner_name")
            .and_then(|v| v.as_str())
            .filter(|name| !name.trim().is_empty())
            .map_or_else(|| runner.clone(), String::from);
        let phase = payload
            .get("phase")
            .cloned()
            .and_then(|phase| serde_json::from_value(phase).ok())
            .unwrap_or(PreparationPhase::Cloning);
        Some(Self {
            runner,
            runner_name,
            phase,
        })
    }
}

/// Whether the Run of `events` waited for a Runner, or was being prepared on
/// one (CORE-441), and never got there (no `RunAssigned` after its
/// `RunWaitingForRunner` or `RunPreparing`): stopped meanwhile, it never had
/// a Runner, and cannot be resumed or reopened in place.
pub fn never_left_queue(events: &[Event]) -> bool {
    let mut waited = false;
    for event in events {
        match event.kind {
            EventKind::RunWaitingForRunner | EventKind::RunPreparing => waited = true,
            EventKind::RunAssigned => waited = false,
            _ => {}
        }
    }
    waited
}
