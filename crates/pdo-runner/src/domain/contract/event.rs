//! What a Runner tells the decision side: progress, the Fin de nœud, its
//! inventory, its heartbeat — each with the class of delivery the contract
//! guarantees for it.

use serde::{Deserialize, Serialize};

use super::wire::{AgentCall, FileBlob, SessionProbe};
use super::AttemptKey;
use crate::domain::disk::DiskReport;
use crate::domain::harness_versions::HarnessVersions;
use crate::domain::host_diagnostics::HostDiagnostics;

/// A Runner's own counter of the events it emits, from 1. The decision side
/// acknowledges a reliable event by its number.
pub type EventSeq = u64;

/// How the contract delivers an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryClass {
    /// Resent until the decision side acknowledges it, and idempotent on its
    /// [`AttemptKey`]: the decision side applies it once.
    Reliable,
    /// Sent once; a lost one is superseded by the next.
    BestEffort,
}

/// A live Tentative a Runner found when the link opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveAttempt {
    pub key: AttemptKey,
    /// Whether its session is still alive.
    pub session_alive: bool,
}

/// The gauges of a live session, sampled by the Runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionGauge {
    /// The agent works.
    Working,
    /// The agent sits idle at its prompt.
    Idle,
    /// The agent is blocked on its harness's usage-limit menu.
    BlockedOnLimit,
    /// The agent asked the human a question and waits for the answer.
    AwaitingAnswer,
}

/// What became of a Tentative, as the decision side ruled it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeOutcome {
    Completed,
    Failed,
    Skipped,
}

/// What the delivery of a Tentative's work did to the Run's branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Delivery {
    /// The work is on the Run's branch; `before == after` is the no-op.
    Delivered { before: String, after: String },
    /// The merge-back conflicted and was resolved in the node's favour.
    ResolvedInNodeFavour {
        pipeline_tip: String,
        node_tip: String,
        merge_commit: String,
        conflicting_files: Vec<String>,
    },
    /// The merge-back conflicted and was aborted.
    Conflict {
        detail: String,
        pipeline_tip: String,
        node_tip: String,
        conflicting_files: Vec<String>,
    },
    /// Nothing was delivered (the outcome was not a completion, or the Run's
    /// workspace is gone).
    NotDelivered,
}

/// The Fin de nœud: what a Runner reports once a Tentative ended. Reliable:
/// resent until acknowledged, applied once per [`AttemptKey`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeEnded {
    pub key: AttemptKey,
    pub outcome: NodeOutcome,
    pub delivery: Delivery,
    /// The outputs the Tentative wrote (relative paths).
    #[serde(default)]
    pub outputs: Vec<String>,
    /// The commit the Run's branch points at once the Tentative ended.
    #[serde(default)]
    pub commit: Option<String>,
    /// Where the Tentative's transcripts are (paths the Runner can read).
    #[serde(default)]
    pub transcript_refs: Vec<String>,
    /// The outputs themselves (relative to the Run's worktree), from a Runner
    /// that does not share the daemon's disk.
    #[serde(default)]
    pub files: Vec<FileBlob>,
    /// The Tentative's transcripts, compressed (relative to the harness's
    /// conversation directory), from a Runner that does not share the
    /// daemon's disk.
    #[serde(default)]
    pub transcripts: Vec<FileBlob>,
}

/// One event of a Runner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum RunnerEvent {
    /// The Tentative's session is up.
    NodeLaunched {
        key: AttemptKey,
        #[serde(default)]
        base_sha: Option<String>,
    },
    /// The launch failed after the Runner accepted it.
    LaunchFailed { key: AttemptKey, reason: String },
    /// The agent ended its turn (the turn-end hook or the sweep saw it).
    TurnEnded { key: AttemptKey },
    /// The session died without a node end. With the diagnostics of the
    /// Runner's machine read then (revision 6).
    SessionEnded {
        key: AttemptKey,
        reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<HostDiagnostics>,
    },
    /// The agent asked to complete: the call it made and the outputs it
    /// wrote, from a Runner that does not share the daemon's disk. Reliable:
    /// a completion asked while the link was down is applied once it is back.
    CompletionRequested {
        key: AttemptKey,
        #[serde(default)]
        call: Option<AgentCall>,
        #[serde(default)]
        files: Vec<FileBlob>,
    },
    /// The Fin de nœud.
    NodeEnded(NodeEnded),
    /// What the Runner found live when the link opened.
    Inventory { live: Vec<LiveAttempt> },
    /// A chunk of a session's terminal.
    TerminalOutput { key: AttemptKey, bytes: Vec<u8> },
    /// Tokens a Tentative spent since the last report.
    TokenUsage {
        key: AttemptKey,
        input: u64,
        output: u64,
    },
    /// The gauges of a live session.
    SessionState {
        key: AttemptKey,
        gauge: SessionGauge,
    },
    /// What changed in the `live/` folder of a live Tentative since the last
    /// report, from a Runner that does not share the daemon's disk: the files
    /// written (paths relative to that folder) and the ones gone. A lost one
    /// is superseded: the Runner sends a file again until a report of it left.
    LiveArtifacts {
        key: AttemptKey,
        #[serde(default)]
        files: Vec<FileBlob>,
        #[serde(default)]
        removed: Vec<String>,
    },
    /// What changed in the outputs of a live Tentative since the last report,
    /// like [`RunnerEvent::LiveArtifacts`] (CORE-505): every port folder of
    /// its iteration, `live/` aside, paths relative to the iteration's folder
    /// (`out/output.md`, `shots/a.png`); the daemon's mirror holds them
    /// before the completion, so a relaunch on another Runner restores them.
    /// Revision 4
    /// ([`OUTPUTS_RELAY_REVISION`](super::OUTPUTS_RELAY_REVISION)): never sent
    /// on a link that settled below it.
    OutputsChanged {
        key: AttemptKey,
        #[serde(default)]
        files: Vec<FileBlob>,
        #[serde(default)]
        removed: Vec<String>,
    },
    /// The Runner is alive.
    Heartbeat,
    /// The probes of the Runner's sessions, sent with its heartbeat, and
    /// the diagnostics of its machine (revision 6).
    SessionsProbe {
        sessions: Vec<SessionProbe>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<HostDiagnostics>,
    },
    /// The *Santé du disque* of the Runner, sent with its heartbeat.
    /// Protocol 3: never sent on a link that settled on 2.
    DiskReport(DiskReport),
    /// The versions of the Runner's harnesses changed since it last declared
    /// them (its `Welcome`, or the previous event): the new ones, whole, to
    /// replace them. Revision 10
    /// ([`HARNESS_VERSIONS_REVISION`](super::HARNESS_VERSIONS_REVISION)):
    /// never sent on a link that settled below it.
    HarnessVersions { harnesses: HarnessVersions },
}

impl RunnerEvent {
    /// The class of delivery the contract guarantees for this event.
    pub fn class(&self) -> DeliveryClass {
        match self {
            RunnerEvent::NodeLaunched { .. }
            | RunnerEvent::LaunchFailed { .. }
            | RunnerEvent::TurnEnded { .. }
            | RunnerEvent::SessionEnded { .. }
            | RunnerEvent::CompletionRequested { .. }
            | RunnerEvent::NodeEnded(_)
            | RunnerEvent::Inventory { .. } => DeliveryClass::Reliable,
            RunnerEvent::TerminalOutput { .. }
            | RunnerEvent::TokenUsage { .. }
            | RunnerEvent::SessionState { .. }
            | RunnerEvent::LiveArtifacts { .. }
            | RunnerEvent::OutputsChanged { .. }
            | RunnerEvent::Heartbeat
            | RunnerEvent::SessionsProbe { .. }
            | RunnerEvent::DiskReport(_)
            | RunnerEvent::HarnessVersions { .. } => DeliveryClass::BestEffort,
        }
    }

    /// The Tentative the event is about, `None` for the Runner-wide ones.
    pub fn key(&self) -> Option<&AttemptKey> {
        match self {
            RunnerEvent::NodeLaunched { key, .. }
            | RunnerEvent::LaunchFailed { key, .. }
            | RunnerEvent::TurnEnded { key }
            | RunnerEvent::SessionEnded { key, .. }
            | RunnerEvent::CompletionRequested { key, .. }
            | RunnerEvent::TerminalOutput { key, .. }
            | RunnerEvent::TokenUsage { key, .. }
            | RunnerEvent::SessionState { key, .. }
            | RunnerEvent::LiveArtifacts { key, .. }
            | RunnerEvent::OutputsChanged { key, .. } => Some(key),
            RunnerEvent::NodeEnded(ended) => Some(&ended.key),
            RunnerEvent::Inventory { .. }
            | RunnerEvent::Heartbeat
            | RunnerEvent::SessionsProbe { .. }
            | RunnerEvent::DiskReport(_)
            | RunnerEvent::HarnessVersions { .. } => None,
        }
    }

    /// The name of the event's kind, as the wire spells it.
    pub fn kind(&self) -> &'static str {
        match self {
            RunnerEvent::NodeLaunched { .. } => "node_launched",
            RunnerEvent::LaunchFailed { .. } => "launch_failed",
            RunnerEvent::TurnEnded { .. } => "turn_ended",
            RunnerEvent::SessionEnded { .. } => "session_ended",
            RunnerEvent::CompletionRequested { .. } => "completion_requested",
            RunnerEvent::NodeEnded(_) => "node_ended",
            RunnerEvent::Inventory { .. } => "inventory",
            RunnerEvent::TerminalOutput { .. } => "terminal_output",
            RunnerEvent::TokenUsage { .. } => "token_usage",
            RunnerEvent::SessionState { .. } => "session_state",
            RunnerEvent::LiveArtifacts { .. } => "live_artifacts",
            RunnerEvent::OutputsChanged { .. } => "outputs_changed",
            RunnerEvent::Heartbeat => "heartbeat",
            RunnerEvent::SessionsProbe { .. } => "sessions_probe",
            RunnerEvent::DiskReport(_) => "disk_report",
            RunnerEvent::HarnessVersions { .. } => "harness_versions",
        }
    }
}

/// An event with the number its Runner gave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sequenced {
    pub seq: EventSeq,
    pub event: RunnerEvent,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> AttemptKey {
        AttemptKey::new("r", "n", 1, 1)
    }

    fn every_event() -> Vec<RunnerEvent> {
        vec![
            RunnerEvent::NodeLaunched {
                key: key(),
                base_sha: Some("abc".into()),
            },
            RunnerEvent::LaunchFailed {
                key: key(),
                reason: "no tmux".into(),
            },
            RunnerEvent::TurnEnded { key: key() },
            RunnerEvent::SessionEnded {
                key: key(),
                reason: "session_died".into(),
                host: Some(HostDiagnostics {
                    mem_available_kb: Some(1024),
                    swap_free_kb: None,
                    tmux_server_alive: Some(true),
                }),
            },
            RunnerEvent::CompletionRequested {
                key: key(),
                call: None,
                files: vec![],
            },
            RunnerEvent::NodeEnded(NodeEnded {
                key: key(),
                outcome: NodeOutcome::Completed,
                delivery: Delivery::Delivered {
                    before: "a".into(),
                    after: "b".into(),
                },
                outputs: vec!["out/output.md".into()],
                commit: Some("b".into()),
                transcript_refs: vec![],
                files: vec![],
                transcripts: vec![],
            }),
            RunnerEvent::Inventory {
                live: vec![LiveAttempt {
                    key: key(),
                    session_alive: true,
                }],
            },
            RunnerEvent::TerminalOutput {
                key: key(),
                bytes: b"hi".to_vec(),
            },
            RunnerEvent::TokenUsage {
                key: key(),
                input: 1,
                output: 2,
            },
            RunnerEvent::SessionState {
                key: key(),
                gauge: SessionGauge::BlockedOnLimit,
            },
            RunnerEvent::LiveArtifacts {
                key: key(),
                files: vec![FileBlob {
                    path: "status.md".into(),
                    bytes: b"# up".to_vec(),
                    gzip: false,
                    link: None,
                    overwrite: true,
                    dir: false,
                }],
                removed: vec!["old.md".into()],
            },
            RunnerEvent::OutputsChanged {
                key: key(),
                files: vec![FileBlob {
                    path: "output.md".into(),
                    bytes: b"done".to_vec(),
                    gzip: false,
                    link: None,
                    overwrite: true,
                    dir: false,
                }],
                removed: vec!["draft.md".into()],
            },
            RunnerEvent::Heartbeat,
            RunnerEvent::SessionsProbe {
                sessions: vec![SessionProbe {
                    session: "pdo-r-n-iter-1".into(),
                    alive: true,
                    last_output_ms: Some(1),
                    closed_ms: None,
                }],
                host: None,
            },
            RunnerEvent::DiskReport(DiskReport {
                filesystems: vec![],
                runs: vec![],
                measured_at: None,
            }),
            RunnerEvent::HarnessVersions {
                harnesses: [("claude".to_string(), "2.1.355".to_string())].into(),
            },
        ]
    }

    #[test]
    fn every_event_round_trips_as_json_under_its_kind() {
        for event in every_event() {
            let json = serde_json::to_value(Sequenced {
                seq: 7,
                event: event.clone(),
            })
            .unwrap();
            assert_eq!(json["event"]["event"], event.kind());
            let back: Sequenced = serde_json::from_value(json).unwrap();
            assert_eq!(back.event, event);
        }
    }

    #[test]
    fn the_node_end_and_the_launch_are_reliable_the_gauges_best_effort() {
        let classes: Vec<(&str, DeliveryClass)> = every_event()
            .iter()
            .map(|e| (e.kind(), e.class()))
            .collect();
        use DeliveryClass::*;
        assert_eq!(
            classes,
            vec![
                ("node_launched", Reliable),
                ("launch_failed", Reliable),
                ("turn_ended", Reliable),
                ("session_ended", Reliable),
                ("completion_requested", Reliable),
                ("node_ended", Reliable),
                ("inventory", Reliable),
                ("terminal_output", BestEffort),
                ("token_usage", BestEffort),
                ("session_state", BestEffort),
                ("live_artifacts", BestEffort),
                ("outputs_changed", BestEffort),
                ("heartbeat", BestEffort),
                ("sessions_probe", BestEffort),
                ("disk_report", BestEffort),
                ("harness_versions", BestEffort),
            ]
        );
    }

    #[test]
    fn a_runner_before_revision_6_sends_no_diagnostics_of_its_machine() {
        let ended: RunnerEvent = serde_json::from_value(serde_json::json!({
            "event": "session_ended",
            "key": {"run_id": "r", "node_id": "n", "iter": 1, "attempt": 1},
            "reason": "session_died",
        }))
        .unwrap();
        assert!(matches!(
            ended,
            RunnerEvent::SessionEnded { host: None, .. }
        ));
        let probe: RunnerEvent = serde_json::from_value(serde_json::json!({
            "event": "sessions_probe",
            "sessions": [],
        }))
        .unwrap();
        assert!(matches!(
            probe,
            RunnerEvent::SessionsProbe { host: None, .. }
        ));
        // Nor does this build send an empty one.
        let none = serde_json::to_value(RunnerEvent::SessionsProbe {
            sessions: vec![],
            host: None,
        })
        .unwrap();
        assert!(none.get("host").is_none());
    }

    #[test]
    fn an_unknown_field_on_an_event_is_ignored() {
        let ended: RunnerEvent = serde_json::from_value(serde_json::json!({
            "event": "node_ended",
            "key": {"run_id": "r", "node_id": "n", "iter": 1, "attempt": 2},
            "outcome": "failed",
            "delivery": {"kind": "not_delivered"},
            "future_field": [1, 2]
        }))
        .unwrap();
        assert_eq!(ended.key().unwrap().attempt, 2);
    }
}
