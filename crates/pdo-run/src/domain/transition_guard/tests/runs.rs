//! What may happen to a Run, and to the laps it runs side by side.

use pretty_assertions::{assert_eq, assert_str_eq};

use super::*;

/// The operator gives up on the result of `cut`, a node that was stopped.
const SKIPPED_AFTER_ITS_STOP: &str =
    r#"node_completed cut#1 {"source": "skip_node", "skipped": true}"#;

#[test]
fn what_the_guard_answers_in_each_status_of_a_run() {
    let asked = [
        "node_started a#2",
        "node_waiting b#1",
        "node_completed a#1",
        "node_auto_completed a#1",
        DONE_AGAIN,
        "node_failed a#1",
        "node_interrupted a#1",
        "node_stale a#1",
        "node_stopped a#1",
        SKIPPED_AFTER_ITS_STOP,
        "node_started",
        "node_completed",
        "node_failed",
        "node_interrupted",
        "node_stale",
        "run_completed",
        "run_halted",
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
        let nodes = "> node_started done#1\n> node_completed done#1\n> node_started cut#1
> node_stopped cut#1\n> node_started a#1";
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
    node_auto_completed a#1
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    node_stopped a#1
    node_completed cut#1 {"source": "skip_node", "skipped": true}
    run_completed
    run_halted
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
    node_auto_completed a#1
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    node_stopped a#1
    node_completed cut#1 {"source": "skip_node", "skipped": true}
    run_completed
    run_halted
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
    node_auto_completed a#1
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    node_stopped a#1
    node_completed cut#1 {"source": "skip_node", "skipped": true}
    run_halted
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
  refused, run run-1 is Paused: cannot complete it:
    run_completed
  retry: Some("run run-1 is Paused: no scheduling on a non-running run — resume the run first")
completed
  refused, run run-1 is Completed: no scheduling on a non-running run — resume the run first:
    node_started a#2
    node_waiting b#1
  refused, run run-1 is Completed: cannot complete node a iter 1 — resume the run first:
    node_completed a#1
    node_auto_completed a#1
  allowed:
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    node_stopped a#1
    run_halted
    run_resumed
    command_issued
  refused, run run-1 is Completed: cannot complete node cut iter 1 — resume the run first:
    node_completed cut#1 {"source": "skip_node", "skipped": true}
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
    node_auto_completed a#1
  allowed:
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    node_stopped a#1
    run_halted
    run_resumed
    command_issued
  refused, run run-1 is Failed: cannot complete node cut iter 1 — resume the run first:
    node_completed cut#1 {"source": "skip_node", "skipped": true}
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
  refused, run run-1 is Failed: cannot complete it:
    run_completed
  retry: Some("run run-1 is Failed: no scheduling on a non-running run — resume the run first")
skipped
  refused, run run-1 is Skipped: no scheduling on a non-running run — resume the run first:
    node_started a#2
    node_waiting b#1
  refused, run run-1 is Skipped: cannot complete node a iter 1 — resume the run first:
    node_completed a#1
    node_auto_completed a#1
  allowed:
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    node_stopped a#1
    run_halted
    run_resumed
    command_issued
  refused, run run-1 is Skipped: cannot complete node cut iter 1 — resume the run first:
    node_completed cut#1 {"source": "skip_node", "skipped": true}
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
  refused, run run-1 is Skipped: cannot complete it:
    run_completed
  retry: Some("run run-1 is Skipped: no scheduling on a non-running run — resume the run first")
halted
  refused, run run-1 is Halted: no scheduling on a non-running run — resume the run first:
    node_started a#2
    node_waiting b#1
  refused, run run-1 is Halted: cannot complete node a iter 1 — resume the run first:
    node_completed a#1
    node_auto_completed a#1
  allowed:
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    node_stopped a#1
    run_halted
    run_resumed
    command_issued
  refused, run run-1 is Halted: cannot complete node cut iter 1 — resume the run first:
    node_completed cut#1 {"source": "skip_node", "skipped": true}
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
  refused, run run-1 is Halted: cannot complete it:
    run_completed
  retry: Some("run run-1 is Halted: no scheduling on a non-running run — resume the run first")
archived
  refused, run run-1 is Archived: no scheduling on a non-running run — resume the run first:
    node_started a#2
    node_waiting b#1
  refused, run run-1 is Archived: cannot complete node a iter 1 — resume the run first:
    node_completed a#1
    node_auto_completed a#1
  allowed:
    node_failed a#1
    node_interrupted a#1
    node_stale a#1
    node_stopped a#1
    run_halted
    run_resumed
    command_issued
  refused, run run-1 is Archived: cannot complete node cut iter 1 — resume the run first:
    node_completed cut#1 {"source": "skip_node", "skipped": true}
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
  refused, run run-1 is Archived: cannot complete it:
    run_completed
  retry: Some("run run-1 is Archived: no scheduling on a non-running run — resume the run first")
"#
    );
    // A Run its routing parked is not over; one that waits for its user for another reason may be.
    let ends = |park: String| {
        let run = run(&format!("> run_started\n> run_interrupted {park}"));
        answer(Some(&run), "run_completed")
    };
    let parked = |code: &str| ends(format!(r#"{{"reason_code": "{code}"}}"#));
    for code in [
        "unrouted",
        "region_exhausted",
        "region_ended_unrouted",
        "region_budget_exhausted",
    ] {
        let refused =
            format!("refused, run run-1 is parked by its routing ({code}): cannot complete it");
        assert_eq!(parked(code), refused);
    }
    assert_eq!(parked("session_died"), "allowed");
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
