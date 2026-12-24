//! What may happen to a node.

use pretty_assertions::assert_str_eq;

use super::*;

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
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
    node_interrupted a#2
    node_stopped a#2
  refused, node a iter 2 was never started (no node_started event): cannot complete:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "children_settled"}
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
    node_completed a#2 {"source": "children_settled"}
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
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
    node_completed a#2 {"source": "children_settled"}
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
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
    node_completed a#2 {"source": "children_settled"}
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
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
  ignored, node a iter 2 is already completed: duplicate completion ignored:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "children_settled"}
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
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
  ignored, node a iter 2 is already completed: duplicate completion ignored:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "children_settled"}
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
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
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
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
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_stopped a#2
  refused, node a iter 2 is Stopped: cannot complete:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "children_settled"}
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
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
    node_completed a#2 {"source": "children_settled"}
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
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
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_failed a#2
    node_stale a#2
    node_stopped a#2
  refused, node a iter 2 is Interrupted: cannot complete:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "children_settled"}
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
  ignored, node a iter 2 is already terminal: interrupt ignored:
    node_interrupted a#2
interrupted before it started
  allowed:
    node_started a#2
    node_started a#1
    node_started a#3
    node_waiting a#2
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
    node_stopped a#2
  refused, node a iter 2 was never started (no node_started event): cannot complete:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "children_settled"}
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
    node_completed a#2 {"source": "children_settled"}
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
running its next lap
  refused, node a iter 3 is still live: refusing concurrent iter 2:
    node_started a#2
    node_waiting a#2
  refused, node a iter 3 is still live: refusing concurrent iter 1:
    node_started a#1
  allowed:
    node_started a#3
  ignored, node a iter 2 is already completed: duplicate completion ignored:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "children_settled"}
    node_completed a#2 {"source": "mark_node_done"}
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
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
    node_completed a#2 {"skipped": true, "reason": "nothing to do"}
    node_completed a#2 {"source": "skip_node", "skipped": true}
    node_completed a#2 {"source": "auto_skip_unreachable", "skipped": true}
    node_interrupted a#2
    node_stopped a#2
  refused, node a iter 1 is still live: refusing concurrent iter 3:
    node_started a#3
  refused, node a iter 2 was never started (no node_started event): cannot complete:
    node_completed a#2
    node_auto_completed a#2
    node_completed a#2 {"source": "children_settled"}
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
