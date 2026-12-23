//! What the guard answers to every event, in each status of a node and of a Run. A new rule shows
//! up as an event that moves to another answer; a new kind of event is one more line asked.

use super::*;
use crate::domain::journal::{events, run};
use pretty_assertions::{assert_eq, assert_str_eq};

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

const LAP_2: [&str; 13] = [
    "node_started a#2",
    "node_started a#1",
    "node_started a#3",
    "node_waiting a#2",
    "node_completed a#2",
    "node_auto_completed a#2",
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

#[test]
fn what_the_guard_answers_in_each_status_of_a_node() {
    let told = NODES.map(|(name, journal)| answers(name, journal, &LAP_2));
    assert_str_eq!(
        told.concat(),
        r#"never started
  allowed:
    node_started a#2
    node_started a#1
    node_started a#3
    node_waiting a#2
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
    node_interrupted a#2
    node_stopped a#2
  refused, node a iter 2 was never started (no node_started event): cannot complete:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "mark_node_done"}
  ignored, node a iter 2 has no started iteration: failure ignored:
    node_failed a#2
  ignored, node a iter 2 has no started iteration: stale marker ignored:
    node_stale a#2
waiting
  allowed:
    node_started a#2
    node_waiting a#2
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
    node_interrupted a#2
    node_stopped a#2
  refused, node a iter 2 is still live: refusing concurrent iter 1:
    node_started a#1
  refused, node a iter 2 is still live: refusing concurrent iter 3:
    node_started a#3
  refused, node a iter 2 is waiting for a session slot: it holds no session, so an agent cannot complete it; a person or the Pipeline Manager can mark it done:
    node_completed a#2
    node_auto_completed a#2
  ignored, node a iter 2 has no started iteration: failure ignored:
    node_failed a#2
  ignored, node a iter 2 has no started iteration: stale marker ignored:
    node_stale a#2
running
  allowed:
    node_started a#2
    node_waiting a#2
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
    node_failed a#2
    node_interrupted a#2
    node_stale a#2
    node_stopped a#2
  refused, node a iter 2 is still live: refusing concurrent iter 1:
    node_started a#1
  refused, node a iter 2 is still live: refusing concurrent iter 3:
    node_started a#3
awaiting its user
  allowed:
    node_started a#2
    node_waiting a#2
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
    node_failed a#2
    node_interrupted a#2
    node_stale a#2
    node_stopped a#2
  refused, node a iter 2 is still live: refusing concurrent iter 1:
    node_started a#1
  refused, node a iter 2 is still live: refusing concurrent iter 3:
    node_started a#3
completed
  refused, node a iter 2 already completed: refusing to re-run it:
    node_started a#2
    node_waiting a#2
  allowed:
    node_started a#1
    node_started a#3
    node_stopped a#2
  ignored, node a iter 2 is already completed: duplicate completion ignored:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
  ignored, node a iter 2 is already terminal: failure ignored:
    node_failed a#2
  ignored, node a iter 2 is already terminal: interrupt ignored:
    node_interrupted a#2
  ignored, node a iter 2 is already terminal: stale marker ignored:
    node_stale a#2
skipped
  refused, node a iter 2 already completed: refusing to re-run it:
    node_started a#2
    node_waiting a#2
  allowed:
    node_started a#1
    node_started a#3
    node_stopped a#2
  ignored, node a iter 2 is already completed: duplicate completion ignored:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
  ignored, node a iter 2 is already terminal: failure ignored:
    node_failed a#2
  ignored, node a iter 2 is already terminal: interrupt ignored:
    node_interrupted a#2
  ignored, node a iter 2 is already terminal: stale marker ignored:
    node_stale a#2
failed
  allowed:
    node_started a#2
    node_started a#1
    node_started a#3
    node_waiting a#2
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
    node_stopped a#2
  ignored, node a iter 2 is already terminal: failure ignored:
    node_failed a#2
  ignored, node a iter 2 is already terminal: interrupt ignored:
    node_interrupted a#2
  ignored, node a iter 2 is already terminal: stale marker ignored:
    node_stale a#2
stopped
  allowed:
    node_started a#2
    node_started a#1
    node_started a#3
    node_waiting a#2
    node_stopped a#2
  refused, node a iter 2 is Stopped: cannot complete:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
  ignored, node a iter 2 is already terminal: failure ignored:
    node_failed a#2
  ignored, node a iter 2 is already terminal: interrupt ignored:
    node_interrupted a#2
  ignored, node a iter 2 is already terminal: stale marker ignored:
    node_stale a#2
stale
  allowed:
    node_started a#2
    node_started a#1
    node_started a#3
    node_waiting a#2
    node_stopped a#2
  refused, node a iter 2 is Stale: cannot complete:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
  ignored, node a iter 2 is already terminal: failure ignored:
    node_failed a#2
  ignored, node a iter 2 is already terminal: interrupt ignored:
    node_interrupted a#2
  ignored, node a iter 2 is already terminal: stale marker ignored:
    node_stale a#2
interrupted
  allowed:
    node_started a#2
    node_started a#1
    node_started a#3
    node_waiting a#2
    node_failed a#2
    node_stale a#2
    node_stopped a#2
  refused, node a iter 2 is Interrupted: cannot complete:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
  ignored, node a iter 2 is already terminal: interrupt ignored:
    node_interrupted a#2
interrupted before it started
  allowed:
    node_started a#2
    node_started a#1
    node_started a#3
    node_waiting a#2
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
    node_stopped a#2
  refused, node a iter 2 was never started (no node_started event): cannot complete:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "mark_node_done"}
  ignored, node a iter 2 has no started iteration: failure ignored:
    node_failed a#2
  ignored, node a is already interrupted: interrupt ignored:
    node_interrupted a#2
  ignored, node a iter 2 has no started iteration: stale marker ignored:
    node_stale a#2
restarted without a slot
  allowed:
    node_started a#2
    node_waiting a#2
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
    node_failed a#2
    node_interrupted a#2
    node_stale a#2
    node_stopped a#2
  refused, node a iter 2 is still live: refusing concurrent iter 1:
    node_started a#1
  refused, node a iter 2 is still live: refusing concurrent iter 3:
    node_started a#3
  refused, node a iter 2 is waiting for a session slot: it holds no session, so an agent cannot complete it; a person or the Pipeline Manager can mark it done:
    node_completed a#2
    node_auto_completed a#2
running its next lap
  refused, node a iter 3 is still live: refusing concurrent iter 2:
    node_started a#2
    node_waiting a#2
  refused, node a iter 3 is still live: refusing concurrent iter 1:
    node_started a#1
  allowed:
    node_started a#3
    node_stopped a#2
  ignored, node a iter 2 is already completed: duplicate completion ignored:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
  ignored, node a iter 2 is already terminal: failure ignored:
    node_failed a#2
  ignored, node a iter 2 is already terminal: interrupt ignored:
    node_interrupted a#2
  ignored, node a iter 2 is already terminal: stale marker ignored:
    node_stale a#2
running its first lap
  refused, node a iter 1 is still live: refusing concurrent iter 2:
    node_started a#2
    node_waiting a#2
  allowed:
    node_started a#1
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
    node_interrupted a#2
    node_stopped a#2
  refused, node a iter 1 is still live: refusing concurrent iter 3:
    node_started a#3
  refused, node a iter 2 was never started (no node_started event): cannot complete:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "mark_node_done"}
  ignored, node a iter 2 has no started iteration: failure ignored:
    node_failed a#2
  ignored, node a iter 2 has no started iteration: stale marker ignored:
    node_stale a#2
"#
    );
}

/// Beside the events: what the scheduler starts, and what the callers of the guard ask.
#[test]
fn what_the_scheduler_may_start_in_each_status_of_a_node() {
    let told = NODES.map(|(name, journal)| {
        let state = run(&format!("> run_started\n{journal}"));
        let start = |iter| spawn_superfluous(&state, "a", iter).unwrap_or("starts".into());
        format!(
            "{name}\n  lap 2: {}\n  lap 3: {}\n  live {:?}, started {}, waiting {}, completed {}\n",
            start(2),
            start(3),
            live_iteration(&state, "a"),
            started_iteration(&state, "a", 2),
            node_waiting(&state, "a", 2),
            duplicate_completion(&state, "a", 2).is_some(),
        )
    });
    assert_str_eq!(
        told.concat(),
        r#"never started
  lap 2: starts
  lap 3: starts
  live None, started false, waiting false, completed false
waiting
  lap 2: node a iter 2 is live: scheduler will not spawn iter 2
  lap 3: node a iter 2 is live: scheduler will not spawn iter 3
  live Some(2), started false, waiting true, completed false
running
  lap 2: node a iter 2 is live: scheduler will not spawn iter 2
  lap 3: node a iter 2 is live: scheduler will not spawn iter 3
  live Some(2), started true, waiting false, completed false
awaiting its user
  lap 2: node a iter 2 is live: scheduler will not spawn iter 2
  lap 3: node a iter 2 is live: scheduler will not spawn iter 3
  live Some(2), started true, waiting false, completed false
completed
  lap 2: node a iter 2 already completed: nothing to spawn
  lap 3: starts
  live None, started false, waiting false, completed true
skipped
  lap 2: node a iter 2 already completed: nothing to spawn
  lap 3: starts
  live None, started false, waiting false, completed true
failed
  lap 2: starts
  lap 3: starts
  live None, started false, waiting false, completed false
stopped
  lap 2: starts
  lap 3: starts
  live None, started false, waiting false, completed false
stale
  lap 2: starts
  lap 3: starts
  live None, started false, waiting false, completed false
interrupted
  lap 2: starts
  lap 3: starts
  live None, started false, waiting false, completed false
interrupted before it started
  lap 2: starts
  lap 3: starts
  live None, started false, waiting false, completed false
restarted without a slot
  lap 2: node a iter 2 is live: scheduler will not spawn iter 2
  lap 3: node a iter 2 is live: scheduler will not spawn iter 3
  live Some(2), started true, waiting true, completed false
running its next lap
  lap 2: node a iter 3 is live: scheduler will not spawn iter 2
  lap 3: node a iter 3 is live: scheduler will not spawn iter 3
  live Some(3), started false, waiting false, completed true
running its first lap
  lap 2: node a iter 1 is live: scheduler will not spawn iter 2
  lap 3: node a iter 1 is live: scheduler will not spawn iter 3
  live Some(1), started false, waiting false, completed false
"#
    );
}

#[test]
fn what_the_guard_answers_in_each_status_of_a_run() {
    let asked = [
        "node_started a#2",
        "node_waiting b#1",
        "node_completed a#1",
        "node_completed done#1",
        "node_failed a#1",
        "node_interrupted a#1",
        "node_stale a#1",
        "node_started",
        "node_completed",
        "node_failed",
        "node_interrupted",
        "node_stale",
        "run_completed",
        "run_resumed",
        "command_issued",
    ];
    let told = [
        ("running", ""),
        ("awaiting_user", "> run_interrupted"),
        ("paused", "> run_paused"),
        ("completed", "> run_completed"),
        ("failed", "> run_failed"),
        ("skipped", "> run_skipped"),
        ("halted", "> run_halted"),
        ("archived", "> run_archived"),
    ]
    .map(|(name, last)| {
        let nodes = "> node_started done#1\n> node_completed done#1\n> node_started a#1";
        let journal = format!("{nodes}\n{last}");
        let state = run(&format!("> run_started\n{journal}"));
        let retry = retry_run_precondition(&state, "a", 1).map(|reason| reason.to_string());
        answers(name, &journal, &asked) + &format!("  retry: {retry:?}\n")
    });
    assert_str_eq!(
        told.concat(),
        r#"running
  refused, node a iter 1 is still live: refusing concurrent iter 2:
    node_started a#2
  allowed:
    node_waiting b#1
    node_completed a#1
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    run_completed
    run_resumed
    command_issued
  ignored, node done iter 1 is already completed: duplicate completion ignored:
    node_completed done#1
  refused, start event without node_id:
    node_started
  refused, completion event without node_id:
    node_completed
  refused, fail event without node_id:
    node_failed
  refused, interrupt event without node_id:
    node_interrupted
  refused, stale event without node_id:
    node_stale
  retry: None
awaiting_user
  refused, node a iter 1 is still live: refusing concurrent iter 2:
    node_started a#2
  allowed:
    node_waiting b#1
    node_completed a#1
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    run_completed
    run_resumed
    command_issued
  ignored, node done iter 1 is already completed: duplicate completion ignored:
    node_completed done#1
  refused, start event without node_id:
    node_started
  refused, completion event without node_id:
    node_completed
  refused, fail event without node_id:
    node_failed
  refused, interrupt event without node_id:
    node_interrupted
  refused, stale event without node_id:
    node_stale
  retry: None
paused
  refused, run run-1 is Paused: no scheduling on a non-running run — resume the run first:
    node_started a#2
    node_waiting b#1
  allowed:
    node_completed a#1
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    run_completed
    run_resumed
    command_issued
  ignored, node done iter 1 is already completed: duplicate completion ignored:
    node_completed done#1
  refused, start event without node_id:
    node_started
  refused, completion event without node_id:
    node_completed
  refused, fail event without node_id:
    node_failed
  refused, interrupt event without node_id:
    node_interrupted
  refused, stale event without node_id:
    node_stale
  retry: Some("run run-1 is Paused: no scheduling on a non-running run — resume the run first")
completed
  refused, run run-1 is Completed: no scheduling on a non-running run — resume the run first:
    node_started a#2
    node_waiting b#1
  refused, run run-1 is Completed: cannot complete node a iter 1 — resume the run first:
    node_completed a#1
  refused, run run-1 is Completed: cannot complete node done iter 1 — resume the run first:
    node_completed done#1
  allowed:
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    run_resumed
    command_issued
  refused, start event without node_id:
    node_started
  refused, completion event without node_id:
    node_completed
  refused, fail event without node_id:
    node_failed
  refused, interrupt event without node_id:
    node_interrupted
  refused, stale event without node_id:
    node_stale
  ignored, the run is already completed:
    run_completed
  retry: Some("run run-1 is Completed: no scheduling on a non-running run — resume the run first")
failed
  refused, run run-1 is Failed: no scheduling on a non-running run — resume the run first:
    node_started a#2
    node_waiting b#1
  refused, run run-1 is Failed: cannot complete node a iter 1 — resume the run first:
    node_completed a#1
  refused, run run-1 is Failed: cannot complete node done iter 1 — resume the run first:
    node_completed done#1
  allowed:
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    run_completed
    run_resumed
    command_issued
  refused, start event without node_id:
    node_started
  refused, completion event without node_id:
    node_completed
  refused, fail event without node_id:
    node_failed
  refused, interrupt event without node_id:
    node_interrupted
  refused, stale event without node_id:
    node_stale
  retry: Some("run run-1 is Failed: no scheduling on a non-running run — resume the run first")
skipped
  refused, run run-1 is Skipped: no scheduling on a non-running run — resume the run first:
    node_started a#2
    node_waiting b#1
  refused, run run-1 is Skipped: cannot complete node a iter 1 — resume the run first:
    node_completed a#1
  refused, run run-1 is Skipped: cannot complete node done iter 1 — resume the run first:
    node_completed done#1
  allowed:
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    run_completed
    run_resumed
    command_issued
  refused, start event without node_id:
    node_started
  refused, completion event without node_id:
    node_completed
  refused, fail event without node_id:
    node_failed
  refused, interrupt event without node_id:
    node_interrupted
  refused, stale event without node_id:
    node_stale
  retry: Some("run run-1 is Skipped: no scheduling on a non-running run — resume the run first")
halted
  refused, run run-1 is Halted: no scheduling on a non-running run — resume the run first:
    node_started a#2
    node_waiting b#1
  refused, run run-1 is Halted: cannot complete node a iter 1 — resume the run first:
    node_completed a#1
  refused, run run-1 is Halted: cannot complete node done iter 1 — resume the run first:
    node_completed done#1
  allowed:
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    run_completed
    run_resumed
    command_issued
  refused, start event without node_id:
    node_started
  refused, completion event without node_id:
    node_completed
  refused, fail event without node_id:
    node_failed
  refused, interrupt event without node_id:
    node_interrupted
  refused, stale event without node_id:
    node_stale
  retry: Some("run run-1 is Halted: no scheduling on a non-running run — resume the run first")
archived
  refused, run run-1 is Archived: no scheduling on a non-running run — resume the run first:
    node_started a#2
    node_waiting b#1
  refused, run run-1 is Archived: cannot complete node a iter 1 — resume the run first:
    node_completed a#1
  refused, run run-1 is Archived: cannot complete node done iter 1 — resume the run first:
    node_completed done#1
  allowed:
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    run_completed
    run_resumed
    command_issued
  refused, start event without node_id:
    node_started
  refused, completion event without node_id:
    node_completed
  refused, fail event without node_id:
    node_failed
  refused, interrupt event without node_id:
    node_interrupted
  refused, stale event without node_id:
    node_stale
  retry: Some("run run-1 is Archived: no scheduling on a non-running run — resume the run first")
"#
    );
    // Nothing to compare with before the Run has a state.
    assert_eq!(answer(None, "node_started a#1"), "allowed");
}

/// The laps of an open collection run side by side; nothing else does.
#[test]
fn the_laps_of_a_collection() {
    let open = r#"> collection_started {"region_id": "fan", "entry": "a", "members": ["a", "b"], "total_items": 3}"#;
    let laps = |name: &str, journal: String, node: &str| {
        let state = run(&format!("> run_started\n{journal}"));
        let laps = (0..=4).map(|iter| {
            let answer = answer(Some(&state), &format!("node_started {node}#{iter}"));
            let start = spawn_superfluous(&state, node, iter).unwrap_or("starts".into());
            format!("  {iter}: {answer} | {start}\n")
        });
        format!("{name}\n{}", laps.collect::<String>())
    };
    let first = "> node_started a#1\n> node_completed a#1\n> node_started a#2";
    let told = [
        laps("lap 2 runs", format!("{open}\n{first}"), "a"),
        laps("another member", format!("{open}\n> node_started b#1"), "b"),
        laps("a node outside", format!("{open}\n> node_started c#1"), "c"),
        laps(
            "the collection is done",
            format!("{open}\n{first}\n> collection_done {{\"region_id\": \"fan\"}}"),
            "a",
        ),
    ];
    assert_str_eq!(
        told.concat(),
        r#"lap 2 runs
  0: refused, node a iter 2 is still live: refusing concurrent iter 0 | node a iter 2 is live: scheduler will not spawn iter 0
  1: refused, node a iter 1 already completed: refusing to re-run it | node a iter 1 already completed: nothing to spawn
  2: allowed | node a iter 2 is live: scheduler will not spawn iter 2
  3: allowed | starts
  4: refused, node a iter 2 is still live: refusing concurrent iter 4 | node a iter 2 is live: scheduler will not spawn iter 4
another member
  0: refused, node b iter 1 is still live: refusing concurrent iter 0 | node b iter 1 is live: scheduler will not spawn iter 0
  1: allowed | node b iter 1 is live: scheduler will not spawn iter 1
  2: allowed | starts
  3: allowed | starts
  4: refused, node b iter 1 is still live: refusing concurrent iter 4 | node b iter 1 is live: scheduler will not spawn iter 4
a node outside
  0: refused, node c iter 1 is still live: refusing concurrent iter 0 | node c iter 1 is live: scheduler will not spawn iter 0
  1: allowed | node c iter 1 is live: scheduler will not spawn iter 1
  2: refused, node c iter 1 is still live: refusing concurrent iter 2 | node c iter 1 is live: scheduler will not spawn iter 2
  3: refused, node c iter 1 is still live: refusing concurrent iter 3 | node c iter 1 is live: scheduler will not spawn iter 3
  4: refused, node c iter 1 is still live: refusing concurrent iter 4 | node c iter 1 is live: scheduler will not spawn iter 4
the collection is done
  0: refused, node a iter 2 is still live: refusing concurrent iter 0 | node a iter 2 is live: scheduler will not spawn iter 0
  1: refused, node a iter 2 is still live: refusing concurrent iter 1 | node a iter 2 is live: scheduler will not spawn iter 1
  2: allowed | node a iter 2 is live: scheduler will not spawn iter 2
  3: refused, node a iter 2 is still live: refusing concurrent iter 3 | node a iter 2 is live: scheduler will not spawn iter 3
  4: refused, node a iter 2 is still live: refusing concurrent iter 4 | node a iter 2 is live: scheduler will not spawn iter 4
"#
    );
}
