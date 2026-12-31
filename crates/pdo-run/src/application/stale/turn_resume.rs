//! The lift of a `turn_ended` wait when the agent takes up a turn again on its
//! own (CORE-495, ADR-0113 §3): woken by the end of its background work, with
//! no person in the loop. The liveness sweep constates it, for every harness
//! with a turn-end substrate.

use std::time::SystemTime;

use tracing::{info, warn};

use super::assess::{informational_event, NodeProbes};
use crate::application::events::{append_event, load_events};
use crate::domain::declared_wait::SOURCE_AGENT_RESUMED;
use crate::domain::event::{Event, EventKind};
use crate::domain::projection;
use crate::domain::state::{AwaitingInfo, RunState, AWAITING_CAUSE_TURN_ENDED};
use crate::Runs;

/// Whether the agent of a node waiting on `wait` took up a turn again on its
/// own: the `NodeResumed` of source [`SOURCE_AGENT_RESUMED`] that lifts it, or
/// `None`.
///
/// Only a `turn_ended` wait: a wait the agent declared (`pdo wait-user`, its
/// native question), a refused completion or a harness's dialog keeps its
/// question until a person answers. Only on a harness with a turn-end
/// substrate, and only on a transcript written **after** the wait was declared,
/// whose tail its harness reads as a turn at work again, or which shows
/// background work still open, wherever it was launched (CORE-532: the turn end was read in a transcript copy a beat late,
/// a Runner's mirror, before the launch of that work reached it): a tail older
/// than the wait is the turn that ended, and an unreadable one says nothing.
pub fn assess_turn_resume(
    probes: &impl NodeProbes,
    run_id: &str,
    node_id: &str,
    iter: i64,
    wait: &AwaitingInfo,
    harness: &str,
) -> Option<Event> {
    if wait.cause != AWAITING_CAUSE_TURN_ENDED
        || !pdo_harness::probes::capabilities(harness).turn_end
    {
        return None;
    }
    let declared_at: SystemTime = chrono::DateTime::parse_from_rfc3339(&wait.since)
        .ok()?
        .with_timezone(&chrono::Utc)
        .into();
    let tail = probes.transcript_tail()?;
    let resumed = tail.mtime > declared_at
        && (pdo_harness::probes::turn_resumed(harness, &tail.text)
            || probes.background_work_open() == Some(true));
    resumed.then(|| {
        informational_event(
            EventKind::NodeResumed,
            run_id,
            node_id,
            iter,
            serde_json::json!({ "source": SOURCE_AGENT_RESUMED }),
        )
    })
}

/// Lift the `turn_ended` wait of `(node_id, iter)` of `run` when its agent took
/// up a turn again ([`assess_turn_resume`]). The sweep's snapshot may be a tick
/// old: the Run's log is read again, and only the very wait the snapshot showed
/// is lifted, never one declared since (a `pdo wait-user` keeps its question).
pub(crate) async fn lift_resumed_turn(
    state: &Runs,
    probes: &impl NodeProbes,
    run: &RunState,
    node_id: &str,
    iter: i64,
    harness: &str,
) {
    let run_id = &run.run_id;
    let Some(wait) = run.nodes.get(node_id).and_then(|n| n.lap_awaiting(iter)) else {
        return;
    };
    let Some(event) = assess_turn_resume(probes, run_id, node_id, iter, wait, harness) else {
        return;
    };
    let still_waiting = match load_events(state, run_id).await {
        Ok(events) => projection::project(&events)
            .and_then(|fresh| fresh.nodes.get(node_id)?.lap_awaiting(iter).cloned())
            .is_some_and(|fresh| &fresh == wait),
        Err(_) => false,
    };
    if !still_waiting {
        return;
    }
    match append_event(state, &event).await {
        Ok(_) => info!(
            "Stale detector: node {node_id} in run {run_id} — its agent resumed on its own; \
             the wait of its turn end is lifted"
        ),
        Err(e) => warn!(
            "Stale detector: the resumed turn of {node_id} in run {run_id} was not recorded: {e}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::stale::detector::{SessionDeathDiagnostics, TranscriptTail};
    use std::time::Duration;

    const TURN_ENDED: &str =
        include_str!("../../../../pdo-harness/tests/fixtures/turn_state/turn_ended.jsonl");
    const METADATA_ONLY: &str =
        include_str!("../../../../pdo-harness/tests/fixtures/turn_state/metadata_only.jsonl");
    const WOKEN: &str = r#"{"type":"user","message":{"role":"user","content":"<task-notification><status>completed</status></task-notification>"}}"#;

    struct Tail(Option<TranscriptTail>);

    impl NodeProbes for Tail {
        fn session_alive(&self) -> bool {
            true
        }
        fn transcript_tail(&self) -> Option<TranscriptTail> {
            self.0.clone()
        }
        fn background_work_open(&self) -> Option<bool> {
            let text = self.0.as_ref().map_or("", |tail| &tail.text);
            Some(pdo_harness::probes::background_work_open(CLAUDE, text))
        }
        fn outputs_valid(&self) -> bool {
            false
        }
        fn capture_pane(&self) -> Option<String> {
            None
        }
        fn session_death_diagnostics(&self) -> SessionDeathDiagnostics {
            SessionDeathDiagnostics::default()
        }
        fn session_closed_at(&self) -> Option<SystemTime> {
            None
        }
    }

    /// A tail of `text` written `after` the wait was declared (negative: before).
    fn tail(text: &str, after: Duration) -> (Tail, AwaitingInfo) {
        let declared = SystemTime::now() - Duration::from_secs(60);
        let mtime = declared + after;
        (
            Tail(Some(TranscriptTail {
                text: text.to_string(),
                mtime,
            })),
            wait(AWAITING_CAUSE_TURN_ENDED, declared),
        )
    }

    fn wait(cause: &str, since: SystemTime) -> AwaitingInfo {
        AwaitingInfo {
            cause: cause.into(),
            message: None,
            since: chrono::DateTime::<chrono::Utc>::from(since)
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            child_run_id: None,
            options: vec![],
            multi: false,
            dialog: None,
            secret: None,
            item: None,
            others_waiting: None,
        }
    }

    fn assess(probes: &Tail, wait: &AwaitingInfo, harness: &str) -> Option<Event> {
        assess_turn_resume(probes, "run1", "worker", 1, wait, harness)
    }

    const CLAUDE: &str = pdo_harness::registry::CLAUDE;

    #[test]
    fn an_agent_woken_after_its_turn_end_lifts_the_wait() {
        let (probes, wait) = tail(&format!("{TURN_ENDED}\n{WOKEN}\n"), Duration::from_secs(10));
        let event = assess(&probes, &wait, CLAUDE).expect("lifted");
        assert_eq!(event.kind, EventKind::NodeResumed);
        assert_eq!(event.node_id.as_deref(), Some("worker"));
        assert_eq!(event.iter, Some(1));
        assert_eq!(
            event.payload,
            Some(serde_json::json!({ "source": "agent_resumed" }))
        );
    }

    /// CORE-532: the wait was declared on a copy of the transcript a beat
    /// late (a Runner's mirror); the copy caught up shows the background work
    /// the agent launched before its turn end, still open.
    #[test]
    fn background_work_seen_open_after_the_wait_lifts_it() {
        let launched = include_str!(
            "../../../../pdo-harness/tests/fixtures/background_work/bash_launched.jsonl"
        );
        let completed = include_str!(
            "../../../../pdo-harness/tests/fixtures/background_work/bash_completed.jsonl"
        );
        let open = format!("{launched}{TURN_ENDED}");
        let (probes, wait) = tail(&open, Duration::from_secs(2));
        let event = assess(&probes, &wait, CLAUDE).expect("lifted");
        assert_eq!(
            event.payload,
            Some(serde_json::json!({ "source": "agent_resumed" }))
        );
        // Written before the wait: the turn end read it already.
        let (probes, mut wait) = tail(&open, Duration::from_secs(2));
        wait.since = chrono::Utc::now().to_rfc3339();
        assert!(assess(&probes, &wait, CLAUDE).is_none());
        // The work ended and the agent handed back: the wait stands.
        let closed = format!("{launched}{completed}{TURN_ENDED}");
        let (probes, wait) = tail(&closed, Duration::from_secs(2));
        assert!(assess(&probes, &wait, CLAUDE).is_none());
    }

    #[test]
    fn a_turn_still_ended_lifts_nothing() {
        let (probes, wait) = tail(TURN_ENDED, Duration::from_secs(10));
        assert!(assess(&probes, &wait, CLAUDE).is_none());
    }

    #[test]
    fn an_unreadable_tail_lifts_nothing() {
        let (probes, wait) = tail(METADATA_ONLY, Duration::from_secs(10));
        assert!(assess(&probes, &wait, CLAUDE).is_none());
        let (_, wait) = tail(WOKEN, Duration::from_secs(10));
        assert!(
            assess(&Tail(None), &wait, CLAUDE).is_none(),
            "no transcript"
        );
    }

    /// The tail the sweep reads may be the very turn that ended, flushed late:
    /// only a write after the declaration can be a new turn.
    #[test]
    fn a_tail_older_than_the_wait_lifts_nothing() {
        let (probes, mut wait) = tail(WOKEN, Duration::from_secs(10));
        wait.since = chrono::Utc::now().to_rfc3339();
        assert!(assess(&probes, &wait, CLAUDE).is_none());
    }

    #[test]
    fn a_wait_of_another_cause_is_never_lifted_by_the_agent() {
        let (probes, turn_end) = tail(WOKEN, Duration::from_secs(10));
        for cause in [
            "declared",
            "completion_not_released",
            "harness_dialog",
            "children_pending",
        ] {
            let other = AwaitingInfo {
                cause: cause.into(),
                ..turn_end.clone()
            };
            assert!(assess(&probes, &other, CLAUDE).is_none(), "{cause}");
        }
    }

    #[test]
    fn a_harness_without_a_turn_end_substrate_is_never_read() {
        let (probes, wait) = tail(WOKEN, Duration::from_secs(10));
        assert!(assess(&probes, &wait, pdo_harness::registry::OPENCODE).is_none());
    }

    #[test]
    fn copilot_and_pi_resume_by_their_own_parsers() {
        let copilot = "{\"type\":\"assistant.turn_end\",\"data\":{}}\n{\"type\":\"assistant.turn_start\",\"data\":{}}\n";
        let (probes, wait) = tail(copilot, Duration::from_secs(10));
        assert!(assess(&probes, &wait, pdo_harness::registry::COPILOT).is_some());
        let pi = r#"{"type":"message","id":"u2","message":{"role":"user","content":[{"type":"text","text":"go on"}]}}"#;
        let (probes, wait) = tail(pi, Duration::from_secs(10));
        assert!(assess(&probes, &wait, pdo_harness::registry::PI).is_some());
    }
}
