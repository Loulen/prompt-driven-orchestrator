//! The last session that ran an iteration, as the journal says it. A « Reopen »
//! whose launch is given up (its harness missing or unknown, CORE-763) records
//! why, but ends no session: the conversation, the refused work and the wait of
//! the session before it are still those of the iteration.

use crate::domain::event::{Event, EventKind};

/// The codes of an interruption that gave a launch up (`node::spawn`).
pub const LAUNCH_GIVEN_UP: [&str; 3] =
    ["harness_binary_missing", "harness_unknown", "spawn_aborted"];

/// Where a journal starts the last session that ran an iteration, and where it
/// is interrupted, if it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastSession {
    pub started: usize,
    pub interrupted: Option<usize>,
}

/// The last session that ran `(node_id, iter)`. `None` when none did: never
/// started, or every launch given up.
pub fn last_session(events: &[Event], node_id: &str, iter: i64) -> Option<LastSession> {
    let mut ran = None;
    let mut open = None;
    for (at, event) in events.iter().enumerate() {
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
                    interrupted: Some(at),
                });
            }
            _ => {}
        }
    }
    let still_open = open.map(|started| LastSession {
        started,
        interrupted: None,
    });
    still_open.or(ran)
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
        last_session(events, "w", 1).map(|last| (last.started, last.interrupted))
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
}
