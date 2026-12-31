//! The last session that ran an iteration, as the journal says it. A « Reopen »
//! whose launch is given up (its harness missing or unknown, CORE-763) records
//! why, but ends no session: the conversation, the refused work and the wait of
//! the session before it are still those of the iteration. So does the Reprise
//! of a Run set aside that could not bring its session back.

use crate::domain::event::{Event, EventKind};

/// The code of a node its Reprise could not bring back (`set_aside::back`).
pub const RESUME_FAILED: &str = "resume_failed";

/// The codes of an interruption that gave a launch up (`node::spawn`), or a
/// Reprise.
pub const LAUNCH_GIVEN_UP: [&str; 4] = [
    "harness_binary_missing",
    "harness_unknown",
    "spawn_aborted",
    RESUME_FAILED,
];

/// Where a journal starts the last session that ran an iteration, and where it
/// ends, if it does: its interruption, or the Mise de côté that stopped it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastSession {
    pub started: usize,
    pub ended: Option<usize>,
}

/// The last session that ran `(node_id, iter)`. `None` when none did: never
/// started, or every launch given up.
pub fn last_session(events: &[Event], node_id: &str, iter: i64) -> Option<LastSession> {
    let mut ran = None;
    let mut open = None;
    for (at, event) in events.iter().enumerate() {
        if event.kind == EventKind::RunSetAside && stops(event, node_id, iter) {
            if let Some(started) = open.take() {
                ran = Some(LastSession {
                    started,
                    ended: Some(at),
                });
            }
            continue;
        }
        if event.node_id.as_deref() != Some(node_id) || event.iter.unwrap_or(1) != iter {
            continue;
        }
        match event.kind {
            EventKind::NodeStarted => open = Some(at),
            // An interruption after that one ends nothing: the session is over.
            EventKind::NodeInterrupted => {
                let Some(started) = open.take().filter(|_| !gives_a_launch_up(event)) else {
                    continue;
                };
                ran = Some(LastSession {
                    started,
                    ended: Some(at),
                });
            }
            _ => {}
        }
    }
    let still_open = open.map(|started| LastSession {
        started,
        ended: None,
    });
    still_open.or(ran)
}

/// Whether a person answered `(node_id, iter)` while its Run was set aside and
/// no session took it up since: that answer reaches nobody (CORE-763).
pub fn kept_answer_lost(events: &[Event], node_id: &str, iter: i64) -> bool {
    let Some(ended) = last_session(events, node_id, iter).and_then(|last| last.ended) else {
        return false;
    };
    events[ended..]
        .iter()
        .filter(|event| event.kind == EventKind::RunResumeAsked)
        .filter_map(|event| event.payload.as_ref()?.get("answer"))
        .any(|answer| answer["node_id"] == node_id && answer["iter"] == iter)
}

/// Whether the Mise de côté `aside` stops the session of `(node_id, iter)`.
fn stops(aside: &Event, node_id: &str, iter: i64) -> bool {
    let payload = aside.payload.as_ref();
    let nodes = payload.and_then(|p| p["nodes"].as_array());
    nodes
        .into_iter()
        .flatten()
        .any(|node| node["node_id"] == node_id && node["iter"].as_i64().unwrap_or(1) == iter)
}

fn gives_a_launch_up(event: &Event) -> bool {
    let payload = event.payload.as_ref();
    let code = payload.and_then(|p| p["reason_code"].as_str());
    code.is_some_and(|code| LAUNCH_GIVEN_UP.contains(&code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn on(kind: EventKind, code: &str) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-12-31T10:00:00Z".into(),
            kind,
            node_id: Some("w".into()),
            iter: Some(1),
            payload: Some(json!({ "reason_code": code })),
        }
    }

    fn started() -> Event {
        on(EventKind::NodeStarted, "")
    }

    fn interrupted(code: &str) -> Event {
        on(EventKind::NodeInterrupted, code)
    }

    fn last(events: &[Event]) -> Option<(usize, Option<usize>)> {
        last_session(events, "w", 1).map(|last| (last.started, last.ended))
    }

    #[test]
    fn it_is_the_last_one_started_with_its_interruption() {
        assert_eq!(last(&[]), None);
        assert_eq!(last(&[started()]), Some((0, None)));
        let died = [started(), interrupted("session_died")];
        assert_eq!(last(&died), Some((0, Some(1))));
        let again = [started(), interrupted("session_died"), started()];
        assert_eq!(last(&again), Some((2, None)));
        assert_eq!(last_session(&died, "w", 2), None);
        assert_eq!(last_session(&died, "other", 1), None);
    }

    #[test]
    fn a_launch_given_up_is_none_and_hides_none() {
        for code in LAUNCH_GIVEN_UP {
            assert_eq!(last(&[interrupted(code)]), None, "{code}");
            assert_eq!(last(&[started(), interrupted(code)]), None, "{code}");
            // Refused before it started, then once started, on its Runner.
            let mut log = vec![started(), interrupted("session_died"), interrupted(code)];
            assert_eq!(last(&log), Some((0, Some(1))), "{code}");
            log.extend([started(), interrupted(code)]);
            assert_eq!(last(&log), Some((0, Some(1))), "{code}");
        }
    }

    #[test]
    fn a_kept_answer_is_lost_until_a_session_takes_it_up() {
        let aside = Event {
            node_id: None,
            iter: None,
            payload: Some(json!({ "nodes": [{ "node_id": "w", "iter": 1 }] })),
            ..on(EventKind::RunSetAside, "")
        };
        let asked = |payload| Event {
            node_id: None,
            iter: None,
            payload: Some(payload),
            ..on(EventKind::RunResumeAsked, "")
        };
        let to = |node: &str| {
            asked(
                json!({ "source": "reply", "answer": { "node_id": node, "iter": 1, "text": "blue" } }),
            )
        };
        let lost = |events: &[Event]| kept_answer_lost(events, "w", 1);
        let missing = || interrupted("harness_binary_missing");

        let mut log = vec![started(), aside.clone(), to("w"), missing()];
        assert!(lost(&log), "its Reprise given up");
        log.extend([started(), missing()]);
        assert!(lost(&log), "a Reopen given up too");
        log.extend([started(), interrupted("session_died")]);
        assert!(!lost(&log), "a session came back since");

        for other in [to("other"), asked(json!({ "source": "resume" }))] {
            assert!(!lost(&[started(), aside.clone(), other, missing()]));
        }
        assert!(!lost(&[started(), interrupted("session_died"), missing()]));
        assert!(!lost(&[missing()]));
    }

    /// The Mise de côté stops the session of `w`, and of no other node.
    #[test]
    fn a_set_aside_ends_the_session_it_stops() {
        let aside = |node: &str| Event {
            node_id: None,
            iter: None,
            payload: Some(json!({ "nodes": [{ "node_id": node, "iter": 1 }] })),
            ..on(EventKind::RunSetAside, "")
        };
        assert_eq!(last(&[started(), aside("w")]), Some((0, Some(1))));
        assert_eq!(last(&[started(), aside("other")]), Some((0, None)));
        let resumed = [started(), aside("w"), started()];
        assert_eq!(last(&resumed), Some((2, None)));
        for code in LAUNCH_GIVEN_UP {
            // Its Reprise given up: before its session starts, then once started.
            let mut log = vec![started(), aside("w"), interrupted(code)];
            assert_eq!(last(&log), Some((0, Some(1))), "{code}");
            log = vec![started(), aside("w"), started(), interrupted(code)];
            assert_eq!(last(&log), Some((0, Some(1))), "{code}");
        }
    }
}
