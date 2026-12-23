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

/// The events asked after `journal`, by answer.
fn answers(name: &str, journal: &str, asked: &[&str]) -> String {
    let state = run(&format!("> run_started\n{journal}"));
    let mut by_answer: Vec<(String, Vec<&str>)> = Vec::new();
    for event in asked {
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

const LAP_2: [&str; 14] = [
    "node_started a#2",
    "node_started a#1",
    "node_started a#3",
    "node_waiting a#2",
    "node_completed a#2",
    "node_auto_completed a#2",
    r#"node_completed a#2 {"source": "children_settled"}"#,
    r#"node_completed a#2 {"source": "mark_node_done"}"#,
    r#"node_completed a#2 {"source": "skip_node", "skipped": true}"#,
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
