//! The **Résumé de Run** (ADR-0084): what the lists and the access checks
//! read of a Run, persisted beside its event log and written in the same
//! transaction as the event that changes it. Never behind the log, which
//! stays the only source of truth and rebuilds it whole ([`summarize`]).
//!
//! It holds the fields of `GET /runs` and of `GET /runs/{id}/children`, the
//! parent of a Run, its primary repository and the Projet recorded at its
//! launch (ADR-0087), which the access checks read, its activity, which
//! the date filter of the lists reads, and the status of each of its working
//! nodes, which the row of the list draws as its progress, and the name of
//! each named node, which the extensions read (API 0.37).

use std::collections::BTreeMap;

use pdo_kernel::Actor;
use pdo_session::domain::hosted_target::HostedTarget;
use pdo_session::domain::names::{session_run_session_name, support_session_name_of};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::domain::child_awaiting::{child_awaiting_reason, AwaitingTree, ChildWait};
use crate::domain::event::{Event, EventKind};
use crate::domain::projection::{is_stalled, project};
use crate::domain::provenance::RunProvenance;
use crate::domain::run_activity::{activity_of, ActivitySpan};
use crate::domain::session_run::opener::SessionOpener;
use crate::domain::state::{
    never_left_queue, ArchiveIncomplete, NodeStatus, PreparationFailure, RunPreparation, RunState,
    RunStatus, SetAside,
};

/// The shape of [`RunSummary`]: the Résumés written under another version
/// are rebuilt from the event log at boot. Bump it with any change of the
/// fields or of how they are derived.
pub const SUMMARY_VERSION: i64 = 19;

/// One Run, as the lists show it and the access checks read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunSummary {
    pub run_id: String,
    pub pipeline_name: String,
    pub status: RunStatus,
    /// The "no forward progress" overlay of the list (#180), as
    /// [`is_stalled`] derives it from the nodes.
    pub stalled: bool,
    pub name: Option<String>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    /// When a Run that waited for a Runner left the queue and started (API
    /// 0.46): the start the list says, `started_at` staying its creation.
    #[serde(default)]
    pub left_queue_at: Option<String>,
    /// Stopped while it waited for a Runner: nothing of it ever started.
    #[serde(default)]
    pub never_had_a_runner: bool,
    /// A Run en préparation (CORE-441): where, and its phase.
    #[serde(default)]
    pub preparation: Option<RunPreparation>,
    /// Why its preparation failed (CORE-442): the Runner, the phase, the
    /// cause, for the Failed row's second line.
    #[serde(default)]
    pub preparation_failure: Option<Box<PreparationFailure>>,
    /// A Run set aside (ADR-0133): where its Reprise stands.
    #[serde(default)]
    pub set_aside: Option<Box<SetAside>>,
    /// When it was last archived: the instant of its last `RunArchived`
    /// (CONTEXT.md « Archivés à la demande »); `None` for a Run not archived.
    #[serde(default)]
    pub archived_at: Option<String>,
    /// The status it ended on before it was archived, which its row in the
    /// section Archived draws: `None` for a Run not archived, or archived
    /// while it was live.
    #[serde(default)]
    pub archived_from: Option<RunStatus>,
    /// Its Archivage incomplet, while its teardown left folders on the disk:
    /// the row of the section Archived says so and offers its Retry.
    #[serde(default)]
    pub archive_incomplete: Option<Box<ArchiveIncomplete>>,
    pub failure_reason: Option<String>,
    pub awaiting_reason: Option<String>,
    pub awaiting_reason_code: Option<String>,
    /// How many started nodes the Run, past `End`, still waits for (ADR-0086).
    #[serde(default)]
    pub waiting_for_started_nodes: Option<u32>,
    pub triggered_by: Option<String>,
    pub created_by: Option<Actor>,
    /// Where it comes from, when an extension created it with a Provenance.
    #[serde(default)]
    pub provenance: Option<RunProvenance>,
    pub parent_run_id: Option<String>,
    pub parent_node_id: Option<String>,
    /// The primary repository the Run names; `None` for a Run older than the
    /// create boundary (ADR-0033), which works in the daemon's repo root.
    pub target_repo: Option<String>,
    /// A Run sans dépôt (CORE-383): it names none, and is never read as
    /// working in the daemon's repo root.
    #[serde(default)]
    pub no_repo: bool,
    /// The run dir its `RunStarted` froze (CORE-383), `None` for a Run in its
    /// repository's `.pdo/runs/<id>/`.
    #[serde(default)]
    pub run_dir: Option<String>,
    /// It runs in a container: so does its shell.
    #[serde(default)]
    pub sandboxed: bool,
    /// The registry pipeline it was created from, and the number of the
    /// version it launched (ADR-0088): the history counts its Runs.
    #[serde(default)]
    pub pipeline_id: Option<String>,
    #[serde(default)]
    pub pipeline_version: Option<u32>,
    /// The Projet the Run was launched in (ADR-0087); `None` for none.
    #[serde(default)]
    pub project_id: Option<String>,
    /// What opened it, for a Run de session; `None` for any other Run.
    #[serde(default)]
    pub session: Option<SessionOpener>,
    /// The instant of its last activity; `None` for a Run with none.
    #[serde(default)]
    pub last_activity_at: Option<String>,
    /// Its spans of activity, oldest first (CONTEXT.md « Activité d'un Run »).
    #[serde(default)]
    pub activity: Vec<ActivitySpan>,
    /// Its working nodes (agent, script), in the pipeline's order, with their
    /// status: the progress the row of the list draws.
    #[serde(default)]
    pub nodes: Vec<NodeProgress>,
    /// The name of every node its pipeline names (`node_defs`), by node id:
    /// what an extension's `Host::run_names` reads. A node without a name is
    /// absent.
    #[serde(default)]
    pub node_names: BTreeMap<String, String>,
}

/// One working node of a Run, as the row of the list draws it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NodeProgress {
    pub id: String,
    /// Its name in the pipeline, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    /// `pending` until it has started.
    pub status: NodeStatus,
}

/// The working nodes of `run` (agent, script), in its pipeline's order.
pub(crate) fn working_nodes(run: &RunState) -> Vec<NodeProgress> {
    run.node_defs
        .iter()
        .filter(|def| def.node_type == "agent" || def.node_type == "script")
        .map(|def| NodeProgress {
            id: def.id.clone(),
            name: def.name.clone(),
            status: run
                .nodes
                .get(&def.id)
                .map_or(NodeStatus::Pending, |node| node.status.clone()),
        })
        .collect()
}

/// The name of every node of `run` that has one, by node id.
fn node_names(run: &RunState) -> BTreeMap<String, String> {
    run.node_defs
        .iter()
        .filter_map(|def| {
            let name = def.name.as_deref().filter(|name| !name.is_empty())?;
            Some((def.id.clone(), name.to_string()))
        })
        .collect()
}

impl RunSummary {
    /// What the Operations on its session are asked on, for a Run de session.
    pub fn session_target(&self) -> Option<HostedTarget> {
        let opener = self.session.as_ref()?;
        // Only an Agent de support is asked on its key: its creator's.
        let key = self.created_by.as_ref().map(support_session_name_of);
        Some(HostedTarget::new(
            &session_run_session_name(&self.run_id),
            &opener.extension,
            &key.unwrap_or_default(),
            self.project_id.as_deref(),
        ))
    }

    /// The Résumé of a projected Run whose log is `events`.
    pub fn of(run: &RunState, events: &[Event]) -> Self {
        let activity = activity_of(events);
        Self {
            run_id: run.run_id.clone(),
            pipeline_name: run.pipeline_name.clone(),
            status: run.status.clone(),
            stalled: is_stalled(run),
            name: run.name.clone(),
            started_at: run.started_at.clone(),
            completed_at: run.completed_at.clone(),
            left_queue_at: run.affectation.left_queue_at.clone(),
            never_had_a_runner: run.status.is_terminal() && never_left_queue(events),
            preparation: run.affectation.preparation.clone(),
            preparation_failure: run.affectation.preparation_failure.clone(),
            set_aside: run.affectation.set_aside.clone(),
            archived_at: archived_at(run, events),
            archived_from: archived_from(run, events),
            archive_incomplete: run.archive_incomplete.clone(),
            failure_reason: run.failure_reason.clone(),
            awaiting_reason: run.awaiting_reason.clone(),
            awaiting_reason_code: run.awaiting_reason_code.clone(),
            waiting_for_started_nodes: run.waiting_for_started_nodes,
            triggered_by: run.triggered_by.clone(),
            created_by: run.created_by.clone(),
            provenance: run.provenance.clone(),
            parent_run_id: run.parent_run_id.clone(),
            parent_node_id: run.parent_node_id.clone(),
            target_repo: run.target_repo.clone(),
            no_repo: run.place.no_repo,
            run_dir: run.place.run_dir.clone(),
            sandboxed: !run.sandbox.is_off(),
            pipeline_id: run.pipeline_id.clone(),
            pipeline_version: run.pipeline_version.as_ref().map(|v| v.number),
            project_id: run.project_id.clone(),
            session: run.session.as_deref().map(SessionOpener::of),
            last_activity_at: activity.last().map(|span| span.to.clone()),
            activity,
            nodes: working_nodes(run),
            node_names: node_names(run),
        }
    }
}

/// The instant `run` was archived: its last `RunArchived`, while archived.
pub(crate) fn archived_at(run: &RunState, events: &[Event]) -> Option<String> {
    if run.status != RunStatus::Archived {
        return None;
    }
    events
        .iter()
        .rev()
        .find(|e| e.kind == EventKind::RunArchived)
        .map(|e| e.ts.clone())
}

/// The status `run` ended on before its last `RunArchived`, while archived:
/// the projection of its log up to that event. `None` when it was live then.
pub(crate) fn archived_from(run: &RunState, events: &[Event]) -> Option<RunStatus> {
    if run.status != RunStatus::Archived {
        return None;
    }
    let last = events
        .iter()
        .rposition(|e| e.kind == EventKind::RunArchived)?;
    let before = project(&events[..last])?.status;
    (before.is_terminal() && before != RunStatus::Archived).then_some(before)
}

/// The Résumé of the Run whose whole log is `events`; `None` for a log that
/// projects no Run (no `RunStarted`).
pub fn summarize(events: &[Event]) -> Option<RunSummary> {
    project(events).map(|run| RunSummary::of(&run, events))
}

impl AwaitingTree for RunSummary {
    fn run_id(&self) -> &str {
        &self.run_id
    }

    fn parent_run_id(&self) -> Option<&str> {
        self.parent_run_id.as_deref()
    }

    fn status(&self) -> &RunStatus {
        &self.status
    }

    fn as_child_wait(&self) -> ChildWait {
        ChildWait {
            child_id: self.run_id.clone(),
            child_name: self.name.clone().unwrap_or_else(|| self.run_id.clone()),
            parent_node: self.parent_node_id.clone(),
            // A Résumé has no node: only a projected parent shows `since`.
            since: None,
        }
    }

    fn lift(&mut self, child: &ChildWait) {
        self.status = RunStatus::AwaitingUser;
        // Awaiting is not stalled: the list derived `stalled` after the
        // overlay, on a Run no longer `Running`.
        self.stalled = false;
        if self.awaiting_reason.is_none() {
            self.awaiting_reason = Some(child_awaiting_reason(&child.child_name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::child_awaiting::overlay;
    use crate::domain::event::EventKind;
    use pretty_assertions::assert_eq;

    fn ev(run: &str, kind: EventKind, node: Option<&str>, payload: serde_json::Value) -> Event {
        Event {
            id: None,
            run_id: run.into(),
            ts: "2026-10-07T10:00:00Z".into(),
            kind,
            node_id: node.map(str::to_string),
            iter: node.map(|_| 1),
            payload: Some(payload),
        }
    }

    fn started(run: &str, parent: Option<&str>) -> Event {
        let mut payload =
            serde_json::json!({ "pipeline_name": "p", "name": run, "target_repo": "/repo" });
        if let Some(parent) = parent {
            payload["parent_run_id"] = serde_json::json!(parent);
            payload["parent_node_id"] = serde_json::json!("worker");
        }
        ev(run, EventKind::RunStarted, None, payload)
    }

    #[test]
    fn a_log_without_run_started_has_no_summary() {
        assert_eq!(summarize(&[]), None);
        assert_eq!(
            summarize(&[ev(
                "r",
                EventKind::NodeStarted,
                Some("n"),
                serde_json::json!({})
            )]),
            None
        );
    }

    #[test]
    fn a_summary_carries_what_the_list_reads() {
        let summary = summarize(&[started("r", Some("parent"))]).unwrap();
        assert_eq!(summary.run_id, "r");
        assert_eq!(summary.pipeline_name, "p");
        assert_eq!(summary.name.as_deref(), Some("r"));
        assert_eq!(summary.status, RunStatus::Running);
        assert_eq!(summary.parent_run_id.as_deref(), Some("parent"));
        assert_eq!(summary.parent_node_id.as_deref(), Some("worker"));
        assert_eq!(summary.target_repo.as_deref(), Some("/repo"));
        assert_eq!(summary.project_id, None);
        assert!(!summary.stalled);
    }

    #[test]
    fn a_summary_says_whether_the_run_is_sandboxed() {
        for (sandbox, sandboxed) in [("off", false), ("minimal", true)] {
            let mut start = started("r1", None);
            start.payload.as_mut().unwrap()["sandbox"] = sandbox.into();
            assert_eq!(
                summarize(&[start]).unwrap().sandboxed,
                sandboxed,
                "{sandbox}"
            );
        }
    }

    #[test]
    fn a_summary_carries_why_a_preparation_failed() {
        let preparing = ev(
            "r",
            EventKind::RunPreparing,
            None,
            serde_json::json!({ "runner": "8f1c", "runner_name": "Box 1", "phase": "cloning" }),
        );
        let failed = ev(
            "r",
            EventKind::RunFailed,
            None,
            serde_json::json!({ "reason": "refused", "cause": "no token for git.example.com" }),
        );
        let summary = summarize(&[started("r", None), preparing, failed]).unwrap();
        let failure = summary.preparation_failure.expect("its failed preparation");
        assert_eq!(failure.runner_name, "Box 1");
        assert_eq!(failure.cause, "no token for git.example.com");

        let running = summarize(&[started("r", None)]).unwrap();
        assert_eq!(running.preparation_failure, None);
    }

    #[test]
    fn a_summary_carries_a_run_in_preparation_and_one_stopped_meanwhile() {
        let preparing = ev(
            "r",
            EventKind::RunPreparing,
            None,
            serde_json::json!({ "runner": "8f1c", "runner_name": "Box 1", "phase": "cloning" }),
        );
        let summary = summarize(&[started("r", None), preparing.clone()]).unwrap();
        assert_eq!(summary.status, RunStatus::Preparing);
        let preparation = summary.preparation.expect("its preparation");
        assert_eq!(preparation.runner_name, "Box 1");
        assert!(!summary.never_had_a_runner);

        let halted = ev("r", EventKind::RunHalted, None, serde_json::json!({}));
        let stopped = summarize(&[started("r", None), preparing, halted]).unwrap();
        assert_eq!(stopped.preparation, None);
        assert!(
            stopped.never_had_a_runner,
            "stopped before its Runner took it"
        );
    }

    #[test]
    fn a_summary_carries_when_a_run_that_waited_started_or_that_it_never_did() {
        let waits = || {
            ev(
                "r",
                EventKind::RunWaitingForRunner,
                None,
                serde_json::json!({}),
            )
        };
        let mut leaves = ev(
            "r",
            EventKind::RunAssigned,
            None,
            serde_json::json!({ "runner": "8f1c" }),
        );
        leaves.ts = "2026-10-07T10:02:00Z".into();
        let ran = summarize(&[started("r", None), waits(), leaves]).unwrap();
        assert_eq!(ran.left_queue_at.as_deref(), Some("2026-10-07T10:02:00Z"));
        assert!(!ran.never_had_a_runner);

        let still_waiting = summarize(&[started("r", None), waits()]).unwrap();
        assert!(!still_waiting.never_had_a_runner);

        let halted = ev("r", EventKind::RunHalted, None, serde_json::json!({}));
        let stopped = summarize(&[started("r", None), waits(), halted]).unwrap();
        assert_eq!(stopped.left_queue_at, None);
        assert!(stopped.never_had_a_runner);
    }

    #[test]
    fn a_summary_carries_the_working_nodes_in_order_with_their_status() {
        let mut start = started("r", None);
        start.payload.as_mut().unwrap()["node_defs"] = serde_json::json!([
            { "id": "start", "node_type": "start", "view_x": null, "view_y": null, "inputs": [], "outputs": [] },
            { "id": "impl", "name": "Implement", "node_type": "agent", "view_x": null, "view_y": null, "inputs": [], "outputs": [] },
            { "id": "check", "node_type": "script", "view_x": null, "view_y": null, "inputs": [], "outputs": [] },
            { "id": "end", "node_type": "end", "view_x": null, "view_y": null, "inputs": [], "outputs": [] },
        ]);
        let summary = summarize(&[
            start,
            ev(
                "r",
                EventKind::NodeStarted,
                Some("impl"),
                serde_json::json!({}),
            ),
        ])
        .unwrap();
        assert_eq!(
            summary.nodes,
            vec![
                NodeProgress {
                    id: "impl".into(),
                    name: Some("Implement".into()),
                    status: NodeStatus::Running,
                },
                NodeProgress {
                    id: "check".into(),
                    name: None,
                    status: NodeStatus::Pending,
                },
            ]
        );
    }

    #[test]
    fn a_summary_names_every_named_node_whatever_its_type() {
        let mut start = started("r", None);
        start.payload.as_mut().unwrap()["node_defs"] = serde_json::json!([
            { "id": "start", "name": "Début", "node_type": "start", "view_x": null, "view_y": null, "inputs": [], "outputs": [] },
            { "id": "chat", "name": "Assistant", "node_type": "agent", "view_x": null, "view_y": null, "inputs": [], "outputs": [] },
            { "id": "x", "node_type": "script", "view_x": null, "view_y": null, "inputs": [], "outputs": [] },
            { "id": "end", "name": "Fin", "node_type": "end", "view_x": null, "view_y": null, "inputs": [], "outputs": [] },
        ]);
        let summary = summarize(&[start]).unwrap();
        assert_eq!(
            summary.node_names,
            BTreeMap::from([
                ("chat".to_string(), "Assistant".to_string()),
                ("end".to_string(), "Fin".to_string()),
                ("start".to_string(), "Début".to_string()),
            ])
        );
    }

    #[test]
    fn a_summary_carries_the_projet_recorded_at_launch() {
        let mut event = started("r", None);
        event.payload.as_mut().unwrap()["project_id"] = serde_json::json!("prj-1");
        assert_eq!(
            summarize(&[event]).unwrap().project_id.as_deref(),
            Some("prj-1")
        );
    }

    #[test]
    fn a_summary_carries_the_activity_of_the_run() {
        let mut resumed = ev(
            "r",
            EventKind::NodeStarted,
            Some("n"),
            serde_json::json!({}),
        );
        resumed.ts = "2026-10-09T08:00:00Z".into();
        let summary = summarize(&[started("r", None), resumed]).unwrap();
        assert_eq!(
            summary.last_activity_at.as_deref(),
            Some("2026-10-09T08:00:00.000Z")
        );
        assert_eq!(
            summary.activity,
            vec![
                ActivitySpan {
                    from: "2026-10-07T10:00:00.000Z".into(),
                    to: "2026-10-07T10:00:00.000Z".into(),
                },
                ActivitySpan {
                    from: "2026-10-09T08:00:00.000Z".into(),
                    to: "2026-10-09T08:00:00.000Z".into(),
                },
            ]
        );
    }

    #[test]
    fn an_awaiting_child_lifts_its_parent_s_summary() {
        let child = vec![
            started("child", Some("parent")),
            ev(
                "child",
                EventKind::NodeStarted,
                Some("worker"),
                serde_json::json!({}),
            ),
            ev(
                "child",
                EventKind::NodeAwaitingUser,
                Some("worker"),
                serde_json::json!({ "cause": "declared", "message": "q?" }),
            ),
        ];
        let parent = vec![
            started("parent", None),
            ev(
                "parent",
                EventKind::NodeStarted,
                Some("worker"),
                serde_json::json!({}),
            ),
        ];
        let mut summaries = vec![summarize(&parent).unwrap(), summarize(&child).unwrap()];
        overlay(&mut summaries);
        assert_eq!(summaries[0].status, RunStatus::AwaitingUser);
        assert_eq!(
            summaries[0].awaiting_reason.as_deref(),
            Some("child run child is awaiting you")
        );
        assert!(!summaries[0].stalled);
    }
}
