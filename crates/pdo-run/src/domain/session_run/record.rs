//! The session its extension reads, folded from the log of its Run: its
//! state, who started it, its configuration, its journal, the conversation
//! its agent holds.

use std::path::PathBuf;

use pdo_extension_api::{EndReason, WaitReason};
use pdo_kernel::Actor;
use pdo_session::domain::hosted::HostedRecord;
use pdo_session::domain::names::{session_run_session_name, HOSTED_NODE};

use super::{command_of, configuration_of, SessionRun, CONFIGURE, RELAUNCH, TERMINATE, ZOOM};
use crate::domain::event::{Event, EventKind};
use crate::domain::projection::parse_reason_code;

/// The key of a `NodeStarted` payload saying its session tells when its agent
/// asks a question in its harness's dialog.
pub const QUESTION_HOOKS: &str = "question_hooks";

/// Where the session of a Run is, on the daemon's side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Where its agent works.
    pub cwd: PathBuf,
    /// Its `PDO_LIVE_DIR`.
    pub live_dir: PathBuf,
}

/// Why a Run no Runner has a place for waits, when its provider says nothing.
fn no_runner_free() -> WaitReason {
    WaitReason::new("No Runner that can carry it has a free place: it starts once one has")
}

/// The session of the Run de session whose log is `events`; `None` for any
/// other Run. `runner_wait`: why it waits for a Runner, as its provider says
/// it now.
pub fn record_of(
    events: &[Event],
    place: Place,
    runner_wait: Option<WaitReason>,
) -> Option<HostedRecord> {
    let started = events.iter().find(|e| e.kind == EventKind::RunStarted)?;
    let payload = started.payload.as_ref()?;
    let session = SessionRun::of_started(payload)?;
    let id = session_run_session_name(&started.run_id);
    let mut record = HostedRecord::opening(
        &id,
        &session.extension,
        &session.open,
        &place.cwd,
        &started.ts,
    )
    .executed_by(&started.run_id, place.live_dir);
    let opener: Option<Actor> = payload
        .get("created_by")
        .and_then(|v| serde_json::from_value(v.clone()).ok());
    if let Some(actor) = &opener {
        record.opened_by(actor, &started.ts);
    }
    let mut waits_for_runner = false;
    for event in events {
        match event.kind {
            EventKind::RunWaitingForRunner => waits_for_runner = true,
            EventKind::RunAssigned | EventKind::RunPreparing => waits_for_runner = false,
            _ => {}
        }
        apply(&mut record, event);
    }
    if waits_for_runner && record.is_live() {
        record.wait_for(Some(runner_wait.unwrap_or_else(no_runner_free)));
    }
    Some(record)
}

fn apply(record: &mut HostedRecord, event: &Event) {
    let now = event.ts.as_str();
    if let Some((command, payload)) = command_of(event) {
        apply_command(record, event, command, payload);
        return;
    }
    match event.kind {
        EventKind::RunAssigned => record.wait_for(None),
        EventKind::RunCompleted
        | EventKind::RunFailed
        | EventKind::RunSkipped
        | EventKind::RunHalted
        | EventKind::RunInterrupted
        | EventKind::RunArchived => exited(record, event),
        _ if event.node_id.as_deref() != Some(HOSTED_NODE) => {}
        EventKind::NodeWaiting => record.wait_for(Some(at_the_cap(event))),
        EventKind::NodeStarted if event.is_session_back() => {
            record.back(now);
        }
        EventKind::NodeStarted => {
            let payload = event.payload.as_ref();
            let text = |key: &str| {
                let value = payload?.get(key)?.as_str()?;
                (!value.is_empty()).then(|| value.to_string())
            };
            record.conversation_id = text("session_id");
            record.harness = text("harness");
            record.session.question_hooks = payload
                .and_then(|p| p.get(QUESTION_HOOKS)?.as_bool())
                .unwrap_or(false);
            record.run(now);
        }
        EventKind::NodeAwaitingUser => {
            let message = event.payload.as_ref().and_then(|p| {
                let message = p.get("message")?.as_str()?.trim();
                (!message.is_empty()).then(|| message.to_string())
            });
            record.await_user(message, now);
        }
        EventKind::NodeResumed => {
            record.resume(now);
        }
        EventKind::NodeInterrupted
        | EventKind::NodeFailed
        | EventKind::NodeStopped
        | EventKind::NodeCompleted
        | EventKind::NodeAutoCompleted => exited(record, event),
        _ => {}
    }
}

fn apply_command(
    record: &mut HostedRecord,
    event: &Event,
    command: &str,
    payload: &serde_json::Value,
) {
    let now = event.ts.as_str();
    let by = event.actor();
    match (command, by) {
        (TERMINATE, by) => {
            record.end_by(EndReason::Terminated, by.as_ref(), now);
        }
        (RELAUNCH, Some(by)) => {
            record.relaunch(&by, now);
        }
        (CONFIGURE, Some(by)) => {
            if let Some(config) = configuration_of(payload) {
                record.configure(config, &by, now);
            }
        }
        (ZOOM, _) => {
            let zoom = payload.get("zoom").and_then(|v| v.as_u64());
            if let Some(zoom) = zoom.and_then(|zoom| u16::try_from(zoom).ok()) {
                let _ = record.zoom(zoom, now);
            }
        }
        _ => {}
    }
}

/// Its process is gone, or its Run ended: with what `event` says of why.
fn exited(record: &mut HostedRecord, event: &Event) {
    let said = |key: &str| {
        let value = event.payload.as_ref()?.get(key)?.as_str()?.trim();
        (!value.is_empty()).then(|| value.to_string())
    };
    let cause = said("reason").or_else(|| said("message"));
    // `<code>: <sentence>`: people read the sentence.
    let cause = cause.map(|cause| match parse_reason_code(&cause) {
        Some(code) => cause[code.len() + 2..].trim().to_string(),
        None => cause,
    });
    record.end_because(EndReason::Exited, None, cause, &event.ts);
}

/// Every place of the Session cap is taken, as the `NodeWaiting` `event` says.
fn at_the_cap(event: &Event) -> WaitReason {
    let count = |key: &str| event.payload.as_ref()?.get(key)?.as_u64();
    WaitReason::new(match (count("live_sessions"), count("cap")) {
        (Some(live), Some(cap)) => format!(
            "The machine runs as many sessions as it may ({live} of {cap}): it starts once one ends"
        ),
        _ => "The machine runs as many sessions as it may: it starts once one ends".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::session_run::SESSION;
    use pdo_extension_api::{HostedConfig, HostedState, OpenSession};
    use pdo_session::domain::hosted::HostedSessionEventKind;
    use serde_json::json;

    fn alice() -> Actor {
        Actor::Identified {
            namespace: "test".into(),
            id: "alice".into(),
        }
    }

    /// A log, one event a second.
    struct Log(Vec<Event>);

    impl Log {
        fn opened() -> Self {
            let session = SessionRun::new("test", &OpenSession::agent("k").in_project("p1"), None);
            let mut log = Self(Vec::new());
            log.run(
                EventKind::RunStarted,
                json!({ SESSION: session, "created_by": alice() }),
            );
            log
        }

        fn push(&mut self, kind: EventKind, node: bool, payload: serde_json::Value) -> &mut Self {
            let at = self.0.len();
            self.0.push(Event {
                id: Some(at as i64),
                run_id: "r1".into(),
                ts: format!("t{at}"),
                kind,
                node_id: node.then(|| HOSTED_NODE.to_string()),
                iter: node.then_some(1),
                payload: Some(payload),
            });
            self
        }

        fn run(&mut self, kind: EventKind, payload: serde_json::Value) -> &mut Self {
            self.push(kind, false, payload)
        }

        fn node(&mut self, kind: EventKind, payload: serde_json::Value) -> &mut Self {
            self.push(kind, true, payload)
        }

        fn command(&mut self, command: &str, mut payload: serde_json::Value) -> &mut Self {
            payload["command"] = json!(command);
            payload["actor"] = json!(alice());
            self.run(EventKind::CommandIssued, payload)
        }

        fn started(&mut self) -> &mut Self {
            self.node(
                EventKind::NodeStarted,
                json!({ "session_id": "c1", "harness": "claude", "question_hooks": true }),
            )
        }

        fn record(&self) -> HostedRecord {
            let place = Place {
                cwd: "/tree".into(),
                live_dir: "/live".into(),
            };
            record_of(&self.0, place, None).unwrap()
        }
    }

    #[test]
    fn a_run_that_is_no_session_has_no_record() {
        let mut log = Log(Vec::new());
        log.run(EventKind::RunStarted, json!({ "pipeline_name": "p" }));
        let place = Place {
            cwd: "/tree".into(),
            live_dir: "/live".into(),
        };
        assert_eq!(record_of(&log.0, place, None), None);
    }

    #[test]
    fn the_record_follows_the_session_from_its_opening_to_its_relaunch() {
        let mut log = Log::opened();
        let record = log.record();
        assert_eq!(record.id(), "pdo-r1-__session__-iter-1");
        assert_eq!(record.session.run_id.as_deref(), Some("r1"));
        assert_eq!(record.session.state, HostedState::Starting);
        assert_eq!(record.session.started_by, Some(alice()));
        assert_eq!(record.projects(), ["p1"]);
        assert_eq!(record.session.cwd, "/tree");

        log.started();
        let record = log.record();
        assert_eq!(record.session.state, HostedState::Running);
        assert!(record.session.question_hooks);
        assert_eq!(record.conversation_id.as_deref(), Some("c1"));
        assert_eq!(record.harness.as_deref(), Some("claude"));

        log.node(EventKind::NodeAwaitingUser, json!({ "message": "Which?" }));
        let record = log.record();
        assert_eq!(record.session.state, HostedState::AwaitingUser);
        assert_eq!(record.session.wait_message.as_deref(), Some("Which?"));
        log.node(EventKind::NodeResumed, json!({}));
        assert_eq!(log.record().session.state, HostedState::Running);

        log.command(TERMINATE, json!({}))
            .node(
                EventKind::NodeStopped,
                json!({ "reason": "stopped_by_user" }),
            )
            .run(EventKind::RunHalted, json!({ "message": "cancelled" }));
        let record = log.record();
        assert_eq!(record.session.end_reason, Some(EndReason::Terminated));

        log.command(RELAUNCH, json!({}));
        assert_eq!(log.record().session.state, HostedState::Starting);
        log.started();
        let record = log.record();
        assert_eq!(record.session.state, HostedState::Running);
        use HostedSessionEventKind::*;
        let kinds: Vec<_> = record.journal.iter().map(|e| e.kind).collect();
        assert_eq!(
            kinds,
            [
                Opened,
                Running,
                AwaitingUser,
                Resumed,
                Terminated,
                Relaunched,
                Running
            ]
        );
    }

    #[test]
    fn a_session_that_waits_for_a_place_says_why() {
        let mut log = Log::opened();
        log.run(EventKind::RunWaitingForRunner, json!({}));
        let waiting = log.record().session.waiting.unwrap();
        assert!(waiting.reason.contains("No Runner"), "{waiting:?}");
        let told = WaitReason::new("The fleet is full");
        let place = Place {
            cwd: "/tree".into(),
            live_dir: "/live".into(),
        };
        let record = record_of(&log.0, place, Some(told.clone())).unwrap();
        assert_eq!(record.session.waiting, Some(told));
        log.run(EventKind::RunAssigned, json!({ "runner": null }));
        assert_eq!(log.record().session.waiting, None);
        log.node(
            EventKind::NodeWaiting,
            json!({ "live_sessions": 5, "cap": 5 }),
        );
        let record = log.record();
        assert_eq!(record.session.state, HostedState::Starting);
        let waiting = record.session.waiting.unwrap();
        assert!(waiting.reason.contains("5 of 5"), "{waiting:?}");
        log.started();
        assert_eq!(log.record().session.waiting, None);
    }

    #[test]
    fn a_process_gone_ends_it_with_its_cause_and_a_runner_back_brings_it_back() {
        let mut log = Log::opened();
        log.started().node(
            EventKind::NodeInterrupted,
            json!({ "reason": "session_died: the session ended with exit code 3" }),
        );
        let record = log.record();
        assert_eq!(record.session.end_reason, Some(EndReason::Exited));
        assert_eq!(
            record.journal.last().unwrap().message.as_deref(),
            Some("the session ended with exit code 3")
        );
        log.node(EventKind::NodeStarted, json!({ "back": true }));
        let record = log.record();
        assert_eq!(record.session.state, HostedState::Running);
        assert_eq!(record.session.end_reason, None);
        assert_eq!(record.conversation_id.as_deref(), Some("c1"));
    }

    #[test]
    fn its_configuration_and_its_zoom_are_the_last_ones_set() {
        let mut log = Log::opened();
        let config = HostedConfig::default().with_model("opus");
        log.command(CONFIGURE, json!({ "config": config }))
            .command(ZOOM, json!({ "zoom": 150 }));
        let record = log.record();
        assert_eq!(record.session.config, config);
        assert_eq!(record.session.terminal_zoom, 150);
        assert_eq!(record.journal.last().unwrap().by, Some(alice()));
    }
}
