//! The `turn_ended` wait of a harness whose turn end no hook reports
//! (`copilot`, CORE-498, ADR-0113): the liveness sweep reads the turn end in
//! the journal, after its quiet window, and declares the wait of an
//! interactive node, unless background work is open. [`follow_turn`] is the
//! sweep's one entry for the agent's turn, the lift of CORE-495 included.

use std::time::SystemTime;

use super::assess::NodeProbes;
use super::detector::quiet_long_enough;
use crate::domain::event::{Event, EventKind};
use crate::domain::state::RunState;
use crate::Runs;

/// Whether the sweep declares the `turn_ended` wait of `(node_id, iter)`, a
/// running node not awaiting anyone: its harness reports no turn end by a hook,
/// the iteration is interactive, its journal shows no background work open, and
/// the tail of that journal a finished turn, quiet for the turn-end window and
/// written **after** the last lift of a wait of this attempt. A turn end older than that lift is the turn a person already
/// answered: declaring it again would park the node before its agent reads
/// the answer.
pub fn assess_swept_turn_end(
    probes: &impl NodeProbes,
    events: &[Event],
    node_id: &str,
    iter: i64,
    interactive: bool,
    harness: &str,
    now: SystemTime,
) -> bool {
    if !interactive || !pdo_harness::probes::sweep_declares_turn_end_wait(harness) {
        return false;
    }
    // Before the tail (see the probe).
    if probes.background_work_open() != Some(false) {
        return false;
    }
    let Some(tail) = probes.transcript_tail() else {
        return false;
    };
    quiet_long_enough(tail.mtime, now)
        && last_hand_back(events, node_id, iter).is_none_or(|at| tail.mtime > at)
        && pdo_harness::probes::turn_ended(harness, &tail.text)
}

/// When a wait of the current attempt of `(node_id, iter)` was last lifted:
/// its latest `NodeResumed` since its latest `NodeStarted`. A start pins a
/// fresh agent session, hence a fresh journal: it bounds nothing itself.
fn last_hand_back(events: &[Event], node_id: &str, iter: i64) -> Option<SystemTime> {
    let mut last = None;
    for e in events {
        if e.node_id.as_deref() != Some(node_id) || e.iter.unwrap_or(1) != iter {
            continue;
        }
        match e.kind {
            EventKind::NodeStarted => last = None,
            EventKind::NodeResumed => {
                last = chrono::DateTime::parse_from_rfc3339(&e.ts)
                    .ok()
                    .map(|at| SystemTime::from(at.with_timezone(&chrono::Utc)));
            }
            _ => {}
        }
    }
    last
}

/// The agent's turn on `(node_id, iter, awaiting)` of `run`, a node its
/// assessment left running: a node waiting has its `turn_ended` wait lifted
/// when its agent resumed (CORE-495); a node at work has it declared when
/// [`assess_swept_turn_end`] says so (CORE-498), through the session context's
/// own turn-end rule (which reads the background work again and never
/// replaces another wait). The latest lap only: a node carries one wait, which
/// the questions of the other items of a collection would overwrite.
pub(crate) async fn follow_turn(
    state: &Runs,
    probes: &impl NodeProbes,
    events: &[Event],
    run: &RunState,
    (node_id, iter, awaiting): (&str, i64, bool),
    harness: &str,
    now: SystemTime,
) {
    if run.nodes.get(node_id).is_none_or(|n| n.iter != iter) {
        return;
    }
    if awaiting {
        super::turn_resume::lift_resumed_turn(state, probes, run, node_id, iter, harness).await;
        return;
    }
    // Nor does a session wait because its turn ended.
    let interactive = run.session.is_none()
        && run
            .nodes
            .get(node_id)
            .and_then(|n| n.iterations.iter().find(|i| i.iter == iter))
            .is_some_and(|i| i.interactive);
    if assess_swept_turn_end(probes, events, node_id, iter, interactive, harness, now) {
        state
            .waits
            .on_swept_turn_end(&run.run_id, node_id, iter)
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::stale::detector::{
        SessionDeathDiagnostics, TranscriptTail, TURN_END_QUIET_PERIOD,
    };
    use std::time::Duration;

    const COPILOT: &str = pdo_harness::registry::COPILOT;
    const TURN_ENDED: &str =
        include_str!("../../../../pdo-harness/tests/fixtures/transcript/copilot.jsonl");
    const SHELL_LAUNCHED: &str = include_str!(
        "../../../../pdo-harness/tests/fixtures/background_work/copilot_shell_launched.jsonl"
    );
    const SHELL_COMPLETED: &str = include_str!(
        "../../../../pdo-harness/tests/fixtures/background_work/copilot_shell_completed.jsonl"
    );
    const IN_FLIGHT: &str = r#"{"type":"assistant.turn_start","data":{"turnId":"9"}}"#;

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
            Some(pdo_harness::probes::background_work_open(COPILOT, text))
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

    fn now() -> SystemTime {
        SystemTime::now()
    }

    /// A tail of `text`, last written `quiet` ago.
    fn tail(text: &str, quiet: Duration) -> Tail {
        Tail(Some(TranscriptTail {
            text: text.to_string(),
            mtime: now() - quiet,
        }))
    }

    fn settled() -> Duration {
        TURN_END_QUIET_PERIOD + Duration::from_secs(5)
    }

    fn event(kind: EventKind, ago: Duration) -> Event {
        Event {
            id: None,
            run_id: "run1".into(),
            ts: chrono::DateTime::<chrono::Utc>::from(now() - ago)
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            kind,
            node_id: Some("worker".into()),
            iter: Some(1),
            payload: None,
        }
    }

    /// The node started ten minutes ago.
    fn started() -> Vec<Event> {
        vec![event(EventKind::NodeStarted, Duration::from_secs(600))]
    }

    fn assess(probes: &Tail, events: &[Event], interactive: bool, harness: &str) -> bool {
        assess_swept_turn_end(probes, events, "worker", 1, interactive, harness, now())
    }

    #[test]
    fn a_settled_copilot_turn_end_declares_the_wait_of_an_interactive_node() {
        assert!(assess(
            &tail(TURN_ENDED, settled()),
            &started(),
            true,
            COPILOT
        ));
    }

    #[test]
    fn a_non_interactive_node_never_waits() {
        assert!(!assess(
            &tail(TURN_ENDED, settled()),
            &started(),
            false,
            COPILOT
        ));
    }

    #[test]
    fn a_turn_end_within_its_quiet_window_waits_for_the_next_sweep() {
        let fresh = TURN_END_QUIET_PERIOD - Duration::from_secs(5);
        assert!(!assess(&tail(TURN_ENDED, fresh), &started(), true, COPILOT));
    }

    #[test]
    fn a_turn_in_flight_or_no_journal_declares_nothing() {
        let working = format!("{TURN_ENDED}{IN_FLIGHT}\n");
        assert!(!assess(
            &tail(&working, settled()),
            &started(),
            true,
            COPILOT
        ));
        assert!(!assess(&Tail(None), &started(), true, COPILOT));
    }

    /// ADR-0113 §1: the agent waits on its background shell, not on its user;
    /// once the shell's end woke it and it ended its turn, the wait comes.
    #[test]
    fn open_background_work_holds_the_wait_back() {
        assert!(!assess(
            &tail(SHELL_LAUNCHED, settled()),
            &started(),
            true,
            COPILOT
        ));
        let woken = format!("{SHELL_LAUNCHED}{SHELL_COMPLETED}");
        assert!(assess(&tail(&woken, settled()), &started(), true, COPILOT));
    }

    /// A person answered (the wait lifted) after this turn end was written:
    /// the agent has not read the answer yet, the node stays running.
    #[test]
    fn a_turn_end_older_than_the_last_lift_declares_nothing() {
        let mut events = started();
        events.push(event(EventKind::NodeResumed, Duration::from_secs(10)));
        assert!(!assess(
            &tail(TURN_ENDED, settled()),
            &events,
            true,
            COPILOT
        ));
        // A turn end written after the lift does.
        let mut answered = started();
        answered.push(event(EventKind::NodeResumed, settled() * 2));
        assert!(assess(
            &tail(TURN_ENDED, settled()),
            &answered,
            true,
            COPILOT
        ));
    }

    /// The journal of a node that just started is its own (a pinned session):
    /// a turn end written before the start event is still read; a lift from an
    /// earlier attempt, before a restart, bounds nothing.
    #[test]
    fn a_start_bounds_nothing_and_forgets_the_lifts_before_it() {
        let just_started = vec![event(EventKind::NodeStarted, Duration::ZERO)];
        assert!(assess(
            &tail(TURN_ENDED, settled()),
            &just_started,
            true,
            COPILOT
        ));
        let restarted = vec![
            event(EventKind::NodeStarted, Duration::from_secs(600)),
            event(EventKind::NodeResumed, Duration::from_secs(20)),
            event(EventKind::NodeStarted, Duration::from_secs(10)),
        ];
        assert!(assess(
            &tail(TURN_ENDED, settled()),
            &restarted,
            true,
            COPILOT
        ));
    }

    #[test]
    fn a_lift_of_another_node_or_iteration_does_not_count() {
        let mut events = started();
        let mut other = event(EventKind::NodeResumed, Duration::from_secs(10));
        other.node_id = Some("other".into());
        events.push(other);
        let mut later_iter = event(EventKind::NodeResumed, Duration::from_secs(10));
        later_iter.iter = Some(2);
        events.push(later_iter);
        assert!(assess(&tail(TURN_ENDED, settled()), &events, true, COPILOT));
    }

    /// `claude` and `pi` declare their turn end from their hook; the sweep
    /// never doubles it.
    #[test]
    fn a_harness_with_a_turn_end_hook_is_never_declared_by_the_sweep() {
        let claude =
            include_str!("../../../../pdo-harness/tests/fixtures/turn_state/turn_ended.jsonl");
        let harnesses = [
            (pdo_harness::registry::CLAUDE, claude),
            (pdo_harness::registry::PI, TURN_ENDED),
            (pdo_harness::registry::OPENCODE, TURN_ENDED),
        ];
        for (harness, text) in harnesses {
            assert!(
                !assess(&tail(text, settled()), &started(), true, harness),
                "{harness}"
            );
        }
    }
}
