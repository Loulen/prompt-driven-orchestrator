//! The history of the Runs as an extension reads it through its
//! [`Host`](crate::Host): the Runs started in a period
//! ([`HistoricRun`]), the events of one Run in the frozen shape of `/ws`
//! ([`RunEvent`]), and the Messages de pilotage of each of its NodeRuns
//! ([`NodeSteering`]). Derived at each read from the event log and the
//! transcripts, never stored (ADR-0029): an extension builds a historical view
//! on them, its first read included, without accumulating `on_event`.

use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};

use crate::Actor;

/// A period of Runs: the Runs whose start (`RunStarted`) falls in `[from, to)`,
/// two RFC 3339 instants (`2026-11-01T00:00:00Z`), the window of Stats. A
/// malformed or inverted period is refused (`400`), never read as an empty one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RunPeriod {
    /// Inclusive.
    pub from: String,
    /// Exclusive.
    pub to: String,
}

impl RunPeriod {
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
        }
    }
}

/// One Run of a period, as [`Host::runs`](crate::Host::runs) lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HistoricRun {
    pub run_id: String,
    /// When it started (its `RunStarted`), RFC 3339.
    pub started_at: String,
    /// The Pipeline the Run counts under, **absorptions applied** (ADR-0077 of
    /// the core): the absorbent's key for a Run of a renamed or combined
    /// Pipeline, as Stats counts it. The library id when the Run has one, else
    /// its Pipeline's name, else `(unknown)`.
    pub pipeline_id: String,
    /// The name to show for [`Self::pipeline_id`]: the Run's own Pipeline
    /// name, or, for an absorbed Run, the absorbent's.
    pub pipeline_name: String,
    /// The Pipeline key the Run was launched with, before any absorption.
    pub launched_pipeline_id: String,
    /// The version of the Pipeline it launched (ADR-0088 of the core): `None`
    /// for a Run launched outside the registry or before the versions.
    pub pipeline_version: Option<u32>,
    /// Its state, as `GET /runs/{id}` says it (`running`, `awaiting_user`,
    /// `completed`, `failed`, `skipped`, `halted`, `paused`), **before** any
    /// archive: an archived Run keeps the state it ended in, and says it is
    /// archived in [`Self::archived`].
    pub status: String,
    pub archived: bool,
    /// The Run whose Node created it; `None` for a root Run. A child Run is
    /// listed for its own Pipeline.
    pub parent_run_id: Option<String>,
    /// The Projet it was launched in (ADR-0087 of the core); `None` for none.
    pub project_id: Option<String>,
}

impl HistoricRun {
    /// A root Run of `pipeline_id` (launched as such, unabsorbed), `running`,
    /// in no Projet, of no known version.
    pub fn new(
        run_id: impl Into<String>,
        started_at: impl Into<String>,
        pipeline_id: impl Into<String>,
        pipeline_name: impl Into<String>,
    ) -> Self {
        let pipeline_id = pipeline_id.into();
        Self {
            run_id: run_id.into(),
            started_at: started_at.into(),
            launched_pipeline_id: pipeline_id.clone(),
            pipeline_id,
            pipeline_name: pipeline_name.into(),
            pipeline_version: None,
            status: "running".into(),
            archived: false,
            parent_run_id: None,
            project_id: None,
        }
    }

    /// The same Run, launched with the Pipeline key `launched` (absorbed
    /// since under [`Self::pipeline_id`]).
    pub fn launched_as(mut self, launched: impl Into<String>) -> Self {
        self.launched_pipeline_id = launched.into();
        self
    }

    /// The same Run, of the Pipeline version `version`.
    pub fn of_version(mut self, version: Option<u32>) -> Self {
        self.pipeline_version = version;
        self
    }

    /// The same Run, in the state `status`, archived or not.
    pub fn in_status(mut self, status: impl Into<String>, archived: bool) -> Self {
        self.status = status.into();
        self.archived = archived;
        self
    }

    /// The same Run, child of `parent` (`None`: a root Run).
    pub fn child_of(mut self, parent: Option<String>) -> Self {
        self.parent_run_id = parent;
        self
    }

    /// The same Run, launched in the Projet `project` (`None`: in none).
    pub fn in_project(mut self, project: Option<String>) -> Self {
        self.project_id = project;
        self
    }
}

/// One event of a Run, in the frozen shape `/ws` and `GET /runs/{id}/events`
/// carry it: `{"id", "run_id", "ts", "kind", "node_id", "iter", "payload"}`.
/// `kind` is the wire name (`node_completed`), never a Rust enum of the core:
/// an extension ignores a kind it does not know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RunEvent {
    #[serde(default)]
    pub id: Option<i64>,
    pub run_id: String,
    pub ts: String,
    pub kind: String,
    #[serde(default)]
    pub node_id: Option<String>,
    #[serde(default)]
    pub iter: Option<i64>,
    #[serde(default)]
    pub payload: Option<serde_json::Value>,
}

impl RunEvent {
    pub fn new(run_id: impl Into<String>, ts: impl Into<String>, kind: impl Into<String>) -> Self {
        Self {
            id: None,
            run_id: run_id.into(),
            ts: ts.into(),
            kind: kind.into(),
            node_id: None,
            iter: None,
            payload: None,
        }
    }

    /// The same event, about the NodeRun `(node_id, iter)`.
    pub fn on_node(mut self, node_id: impl Into<String>, iter: i64) -> Self {
        self.node_id = Some(node_id.into());
        self.iter = Some(iter);
        self
    }

    /// The same event, carrying `payload`.
    pub fn with_payload(mut self, payload: serde_json::Value) -> Self {
        self.payload = Some(payload);
        self
    }

    /// The Actor who made the event, a person's gesture (`payload.actor`);
    /// `None` for a transition of the Run nobody made, and for an event
    /// written before the gestures named their Actor.
    pub fn actor(&self) -> Option<Actor> {
        let actor = self.payload.as_ref()?.get("actor")?;
        serde_json::from_value(actor.clone()).ok()
    }
}

/// The Messages de pilotage of one attempt of a NodeRun (one `NodeStarted` of
/// an agent Node), as [`Host::run_steering`](crate::Host::run_steering) reads
/// them: the turns a person typed into its main session after its launch,
/// read from its harness's transcript as Stats › Performance reads them (the
/// launch prompt, the daemon's own messages and the tool round-trips never
/// count).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct NodeSteering {
    pub node_id: String,
    pub iter: i64,
    /// The harness the attempt ran on: the coverage is harness by harness.
    pub harness: String,
    /// Whether the Node is interactive (a person is expected to talk to it).
    pub interactive: bool,
    /// How many Messages de pilotage: `Some(0)` for a readable session nobody
    /// typed in, `None` when they cannot be read (never `0` then).
    pub messages: Option<u32>,
    /// Why `messages` is `None`: a harness without a steering source, a
    /// session without identity or transcript, a transcript without a readable
    /// human turn. `None` when `messages` is known.
    pub unreadable: Option<String>,
}

impl NodeSteering {
    /// A readable attempt, `messages` typed into it.
    pub fn read(
        node_id: impl Into<String>,
        iter: i64,
        harness: impl Into<String>,
        messages: u32,
    ) -> Self {
        Self {
            node_id: node_id.into(),
            iter,
            harness: harness.into(),
            interactive: false,
            messages: Some(messages),
            unreadable: None,
        }
    }

    /// An attempt whose Messages de pilotage cannot be read, for `reason`.
    pub fn unreadable(
        node_id: impl Into<String>,
        iter: i64,
        harness: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            node_id: node_id.into(),
            iter,
            harness: harness.into(),
            interactive: false,
            messages: None,
            unreadable: Some(reason.into()),
        }
    }

    /// The same attempt, of an interactive Node.
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// Whether its Messages de pilotage are known.
    pub fn is_readable(&self) -> bool {
        self.messages.is_some()
    }
}

/// Why a read of the history answered nothing: `404` for a Run the core does
/// not know or `actor` may not read (`run` × `read`, the two are the same
/// answer), `500` for a log that could not be read, `503` for a host that
/// keeps no history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HistoryUnread {
    pub status: u16,
    pub message: String,
}

impl HistoryUnread {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    /// `404`: no such Run for this Actor.
    pub fn not_found(run_id: &str) -> Self {
        Self::new(404, format!("no run {run_id}"))
    }

    /// `500`: the log or a source could not be read.
    pub fn failed(message: impl Into<String>) -> Self {
        Self::new(500, message)
    }

    /// `503`: this host keeps no history.
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(503, message)
    }

    /// This refusal, as the answer of a read (a host that answers at once).
    pub fn into_read<T: Send + 'static>(self) -> HistoryRead<T> {
        Box::pin(std::future::ready(Err(self)))
    }
}

/// A read of the history, to await: its answer, or why there is none.
pub type HistoryRead<T> = Pin<Box<dyn Future<Output = Result<T, HistoryUnread>> + Send>>;

/// The answer of a read of the history of a host that keeps none: the
/// default of [`Host::runs`](crate::Host::runs) and its siblings.
pub(crate) fn no_history<T: Send + 'static>() -> HistoryRead<T> {
    HistoryUnread::unavailable("this host keeps no history of the runs").into_read()
}

/// The answer of [`Host::runs`](crate::Host::runs). Await it from a route or a
/// task; from a thread, drive it with `tokio::runtime::Handle::block_on`.
pub type RunsRead = HistoryRead<Vec<HistoricRun>>;

/// The answer of [`Host::run_events`](crate::Host::run_events).
pub type RunEventsRead = HistoryRead<Vec<RunEvent>>;

/// The answer of [`Host::run_steering`](crate::Host::run_steering).
pub type RunSteeringRead = HistoryRead<Vec<NodeSteering>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_reads_the_frozen_shape_of_ws_and_names_its_actor() {
        let wire = serde_json::json!({
            "id": 7, "run_id": "r1", "ts": "2026-11-30T10:00:00Z", "kind": "node_completed",
            "node_id": "build", "iter": 1,
            "payload": { "source": "mark_node_done",
                         "actor": { "kind": "identified", "namespace": "test", "id": "alice" } },
        });
        let event: RunEvent = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(event.kind, "node_completed");
        assert_eq!(
            event.actor(),
            Some(Actor::Identified {
                namespace: "test".into(),
                id: "alice".into()
            })
        );
        assert_eq!(serde_json::to_value(&event).unwrap(), wire);
        let bare = RunEvent::new("r1", "t", "run_started");
        assert_eq!(bare.actor(), None, "nobody made a transition");
        let unknown: RunEvent = serde_json::from_value(serde_json::json!({
            "run_id": "r1", "ts": "t", "kind": "a_kind_of_a_later_core",
        }))
        .unwrap();
        assert_eq!(unknown.kind, "a_kind_of_a_later_core");
    }

    #[test]
    fn an_unreadable_steering_is_never_zero() {
        let read = NodeSteering::read("build", 1, "claude", 0);
        assert!(read.is_readable());
        assert_eq!(read.messages, Some(0));
        let unread =
            NodeSteering::unreadable("chat", 2, "opencode", "no steering source").interactive(true);
        assert!(!unread.is_readable());
        let json = serde_json::to_value(&unread).unwrap();
        assert_eq!(json["messages"], serde_json::Value::Null);
        assert_eq!(json["unreadable"], "no steering source");
        assert_eq!(json["interactive"], true);
        assert_eq!(
            serde_json::from_value::<NodeSteering>(json).unwrap(),
            unread
        );
    }

    #[test]
    fn a_historic_run_says_its_pipeline_before_and_after_absorption() {
        let run = HistoricRun::new("r1", "2026-11-30T10:00:00Z", "deploy", "Deploy")
            .launched_as("deploy-old")
            .of_version(Some(4))
            .in_status("completed", true)
            .child_of(Some("r0".into()))
            .in_project(Some("p1".into()));
        assert_eq!(
            serde_json::to_value(&run).unwrap(),
            serde_json::json!({
                "run_id": "r1", "started_at": "2026-11-30T10:00:00Z",
                "pipeline_id": "deploy", "pipeline_name": "Deploy",
                "launched_pipeline_id": "deploy-old", "pipeline_version": 4,
                "status": "completed", "archived": true,
                "parent_run_id": "r0", "project_id": "p1",
            })
        );
        let root = HistoricRun::new("r2", "t", "p", "P");
        assert_eq!(root.launched_pipeline_id, "p");
        assert_eq!((root.status.as_str(), root.archived), ("running", false));
    }

    #[test]
    fn a_refusal_says_its_status() {
        assert_eq!(HistoryUnread::not_found("r1").status, 404);
        assert_eq!(HistoryUnread::failed("db").status, 500);
        assert_eq!(HistoryUnread::unavailable("none").status, 503);
    }
}
