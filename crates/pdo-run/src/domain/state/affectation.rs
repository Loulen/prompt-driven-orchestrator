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
    /// The names of the extensions whose Plancher imposé put the Run in a
    /// Sandbox nobody chose, when it was placed on the embedded Runner. Absent
    /// for any other Run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sandbox_imposed_by: Option<Vec<String>>,
    /// Its creation chose `off`: under a Plancher imposé, the embedded Runner
    /// does not take it. Internal to the projection, never on the wire; `false`
    /// for a Run older than this record.
    #[serde(skip)]
    pub off_chosen: bool,
    /// A **Run en préparation** (CORE-441): where it is being prepared and
    /// how far. Present while its status is `preparing`, absent once its
    /// Runner holds its workspace or the Run ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preparation: Option<RunPreparation>,
    /// A Run whose preparation failed (CORE-442): where, at which phase, and
    /// why, kept once the Run failed. Absent for any other Run, and for one
    /// stopped while it was prepared. Boxed: the state of a Run travels by
    /// value through deep futures, and a rare field should not weigh on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preparation_failure: Option<Box<PreparationFailure>>,
    /// A Run **mis de côté** (ADR-0133): its sessions stopped, its place
    /// given back, until its Reprise is done. Absent for any other Run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub set_aside: Option<Box<super::SetAside>>,
    /// Its last Reprise after it was set aside: where from, where to, how
    /// long. Absent for a Run never resumed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last_resume: Option<Box<super::LastResume>>,
}

impl RunAffectation {
    /// The Run is on the Runner a `RunAssigned` payload names, cloned there as
    /// it says. Without a payload, where it was.
    pub fn runs_on(&mut self, payload: Option<&serde_json::Value>) {
        let Some(payload) = payload else {
            return;
        };
        let text = |key: &str| payload.get(key).and_then(|v| v.as_str()).map(String::from);
        self.runner = text("runner");
        self.runner_name = text("runner_name");
        self.runner_workspace = text("workspace_root");
        self.runner_prepared_in_ms = payload.get("prepared_in_ms").and_then(|v| v.as_u64());
        self.runner_reference = text("reference");
    }
}

/// Why the preparation of a Run on its Runner failed (CORE-442): the Runner,
/// the phase it failed in, its cause and what to do about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PreparationFailure {
    /// The provider's id of the Runner it was prepared on.
    pub runner: String,
    /// How the provider names that Runner to people.
    pub runner_name: String,
    /// The phase the preparation failed in.
    pub phase: PreparationPhase,
    /// The Run has no repository: its Runner cloned nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub no_repo: bool,
    /// What went wrong, without what to do about it.
    pub cause: String,
    /// What to do about it, when the failure says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub remedy: Option<String>,
    /// The machine code of a named refusal (`git_credentials_refused`, …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub code: Option<String>,
}

impl PreparationFailure {
    /// The failure of `preparation` a `RunFailed` payload describes: its
    /// `cause`, `remedy` and `code` when it names them, else its `reason` as
    /// the cause. `None` without either.
    pub fn of_payload(
        preparation: &RunPreparation,
        payload: Option<&serde_json::Value>,
    ) -> Option<Self> {
        let text = |key: &str| {
            payload
                .and_then(|p| p.get(key))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
        };
        let cause = text("cause").or_else(|| text("reason"))?;
        Some(Self {
            runner: preparation.runner.clone(),
            runner_name: preparation.runner_name.clone(),
            phase: preparation.phase,
            no_repo: preparation.no_repo,
            cause,
            remedy: text("remedy"),
            code: text("code"),
        })
    }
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
    /// The Run has no repository: its Runner makes its folder, and clones
    /// nothing in the `cloning` phase.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub no_repo: bool,
}

/// How far the preparation of a Run on its Runner went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum PreparationPhase {
    /// Its branch pushed, then cloned on the Runner with its secondary
    /// repositories; its folder made there, for a Run without a repository.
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
    /// What its Runner does, as people read it: the word of its phase, or
    /// what `cloning` is for a Run without a repository.
    pub fn doing(&self) -> &'static str {
        match self.phase {
            PreparationPhase::Cloning if self.no_repo => "making its folder",
            phase => phase.word(),
        }
    }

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
        let no_repo = payload.get("no_repo").and_then(|v| v.as_bool()) == Some(true);
        Some(Self {
            runner,
            runner_name,
            phase,
            no_repo,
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
