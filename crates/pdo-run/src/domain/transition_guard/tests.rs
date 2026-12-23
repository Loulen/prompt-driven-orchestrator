//! What the guard answers to every event, in each status of a node and of a Run. A new rule shows
//! up as an event that moves to another answer; a new kind of event is one more line asked.

use super::*;
use crate::domain::journal::{events, run};

mod nodes;
mod runs;

fn answer(state: Option<&RunState>, asked: &str) -> String {
    let event = &events(&format!("> {asked}"))[0];
    match validate_transition(state, event) {
        Verdict::Allow => "allowed".into(),
        Verdict::NoOp { reason } => format!("ignored, {reason}"),
        Verdict::Reject { reason } => format!("refused, {reason}"),
    }
}

/// What the tables do not ask, by status: the guard has an answer there that a document of PDO
/// contradicts, or that none of them gives.
const LEFT_OPEN: [(&str, &[&str]); 11] = [
    ("completed", &["node_stopped a#2", DONE_AGAIN]),
    (
        "skipped",
        &["node_stopped a#2", DONE_AGAIN, "run_completed"],
    ),
    ("running its next lap", &["node_stopped a#2"]),
    (
        "failed",
        &[
            "node_auto_completed a#2",
            r#"node_completed a#2 {"source": "children_settled"}"#,
            DONE_AGAIN,
        ],
    ),
    ("stopped", &[SKIPPED, MARKED_DONE]),
    ("stale", &[SKIPPED, MARKED_DONE]),
    ("interrupted", &[SKIPPED, MARKED_DONE]),
    ("interrupted before it started", &[MARKED_DONE]),
    ("paused", &["run_completed"]),
    ("halted", &[DONE_AGAIN, "run_completed"]),
    ("archived", &[DONE_AGAIN, "run_completed"]),
];
/// `pdo skip`, said by the agent itself.
const OWN_SKIP: &str = r#"node_completed a#2 {"skipped": true, "reason": "nothing to do"}"#;
/// The two gestures by which a person ends a node, and the second completion of one node.
const SKIPPED: &str = r#"node_completed a#2 {"source": "skip_node", "skipped": true}"#;
const MARKED_DONE: &str = r#"node_completed a#2 {"source": "mark_node_done"}"#;
const DONE_AGAIN: &str = "node_completed done#1";

/// The events asked after `journal`, by answer.
fn answers(name: &str, journal: &str, asked: &[&str]) -> String {
    let state = run(&format!("> run_started\n{journal}"));
    let mut by_answer: Vec<(String, Vec<&str>)> = Vec::new();
    let open = LEFT_OPEN.iter().find(|(status, _)| *status == name);
    let open = open.map_or(&[][..], |(_, events)| *events);
    for event in asked.iter().filter(|event| !open.contains(event)) {
        let answer = answer(Some(&state), event);
        match by_answer.iter_mut().find(|(known, _)| *known == answer) {
            Some((_, events)) => events.push(event),
            None => by_answer.push((answer, vec![event])),
        }
    }
    let lines = by_answer
        .iter()
        .map(|(answer, events)| format!("  {answer}:\n    {}\n", events.join("\n    ")));
    format!("{name}\n{}", lines.collect::<String>())
}

const LAP_2: [&str; 15] = [
    "node_started a#2",
    "node_started a#1",
    "node_started a#3",
    "node_waiting a#2",
    "node_completed a#2",
    "node_auto_completed a#2",
    r#"node_completed a#2 {"source": "children_settled"}"#,
    MARKED_DONE,
    OWN_SKIP,
    SKIPPED,
    r#"node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}"#,
    "node_failed a#2",
    "node_interrupted a#2",
    "node_stale a#2",
    "node_stopped a#2",
];

const NODES: [(&str, &str); 14] = [
    ("never started", ""),
    ("waiting", "> node_waiting a#2"),
    ("running", "> node_started a#2"),
    (
        "awaiting its user",
        "> node_started a#2\n> node_awaiting_user a#2",
    ),
    ("completed", "> node_started a#2\n> node_completed a#2"),
    ("skipped", r#"> node_completed a#2 {"skipped": true}"#),
    ("failed", "> node_started a#2\n> node_failed a#2"),
    ("stopped", "> node_started a#2\n> node_stopped a#2"),
    ("stale", "> node_started a#2\n> node_stale a#2"),
    ("interrupted", "> node_started a#2\n> node_interrupted a#2"),
    ("interrupted before it started", "> node_interrupted a#2"),
    (
        "restarted without a slot",
        "> node_started a#2\n> node_waiting a#2",
    ),
    (
        "running its next lap",
        "> node_started a#2\n> node_completed a#2\n> node_started a#3",
    ),
    ("running its first lap", "> node_started a#1"),
];
