//! What a Run still reads of what it plays again.

use super::*;

/// Of the laps a node completed, a Retry inside a loop keeps those before the one it plays again: the
/// node reads as not run, and what follows it reads them (CORE-643). `state/resets.rs` tells the items
/// of a collection.
#[test]
fn the_laps_a_retry_keeps() {
    // Twice from lap 2, then from lap 3, then lap 1 played again.
    follow(
        r#"
> run_started
  run: pipeline_name "", run_id run-1, sandbox off, started_at @0, status running
> node_started a#1
  nodes.a: iter 1, started_at @1, status running
  nodes.a.iterations[0]: iter 1, started_at @1, status running
  run: sessions_spawned 1
> node_completed a#1
  nodes.a: completed_at @2, completed_iters [1], latest_completed_iter 1, status completed
  nodes.a.iterations[0]: completed_at @2, status completed
> node_started a#2
  nodes.a: no completed_at, iter 2, started_at @3, status running
  nodes.a.iterations[1]: iter 2, started_at @3, status running
  run: sessions_spawned 2
> node_completed a#2
  nodes.a: completed_at @4, completed_iters [1,2], latest_completed_iter 2, status completed
  nodes.a.iterations[1]: completed_at @4, status completed
> node_invalidated a {"reason": "invalidated", "from_lap": 2}
  (derived): invalidated ["a"]
  (laps kept): a [1]
  no nodes.a
  no nodes.a.iterations[0]
  no nodes.a.iterations[1]
> node_invalidated a {"from_lap": 2}
> node_started a#2
  no (laps kept)
  nodes.a: completed_iters [1], iter 2, latest_completed_iter 1, started_at @7, status running
  nodes.a.iterations[0]: iter 2, started_at @7, status running
  run: sessions_spawned 3
> node_completed a#2
  nodes.a: completed_at @8, completed_iters [1,2], latest_completed_iter 2, status completed
  nodes.a.iterations[0]: completed_at @8, status completed
> node_started a#3
  nodes.a: no completed_at, iter 3, started_at @9, status running
  nodes.a.iterations[1]: iter 3, started_at @9, status running
  run: sessions_spawned 4
> node_completed a#3
  nodes.a: completed_at @10, completed_iters [1,2,3], latest_completed_iter 3, status completed
  nodes.a.iterations[1]: completed_at @10, status completed
> node_invalidated a {"from_lap": 3}
  (laps kept): a [1,2]
  no nodes.a
  no nodes.a.iterations[0]
  no nodes.a.iterations[1]
> node_started a#1
  no (laps kept)
  nodes.a: iter 1, started_at @12, status running
  nodes.a.iterations[0]: iter 1, started_at @12, status running
  run: sessions_spawned 5
"#,
    );
    // Only what completed is kept. A Retry before the loop, or an older log, keeps nothing.
    follow(
        r#"
> run_started
  run: pipeline_name "", run_id run-1, sandbox off, started_at @0, status running
> node_started a#1
  nodes.a: iter 1, started_at @1, status running
  nodes.a.iterations[0]: iter 1, started_at @1, status running
  run: sessions_spawned 1
> node_failed a#1
  nodes.a: completed_at @2, status failed
  nodes.a.iterations[0]: completed_at @2, status failed
> node_started a#2
  nodes.a: no completed_at, iter 2, started_at @3, status running
  nodes.a.iterations[1]: iter 2, started_at @3, status running
  run: sessions_spawned 2
> node_completed a#2
  nodes.a: completed_at @4, completed_iters [2], latest_completed_iter 2, status completed
  nodes.a.iterations[1]: completed_at @4, status completed
> node_started a#3
  nodes.a: no completed_at, iter 3, started_at @5, status running
  nodes.a.iterations[2]: iter 3, started_at @5, status running
  run: sessions_spawned 3
> node_stopped a#3
  nodes.a: completed_at @6, status stopped
  nodes.a.iterations[2]: completed_at @6, status stopped
> node_invalidated a {"from_lap": 4}
  (derived): invalidated ["a"]
  (laps kept): a [2]
  no nodes.a
  no nodes.a.iterations[0]
  no nodes.a.iterations[1]
  no nodes.a.iterations[2]
> node_invalidated a
  no (laps kept)
> node_started a#1
  nodes.a: iter 1, started_at @9, status running
  nodes.a.iterations[0]: iter 1, started_at @9, status running
  run: sessions_spawned 4
> node_completed a#1
  nodes.a: completed_at @10, completed_iters [1], latest_completed_iter 1, status completed
  nodes.a.iterations[0]: completed_at @10, status completed
> node_invalidated a
  no nodes.a
  no nodes.a.iterations[0]
"#,
    );
    // On the lap that runs again its branch is not taken: the lap kept still delivers.
    follow(
        r#"
> run_started
  run: pipeline_name "", run_id run-1, sandbox off, started_at @0, status running
> node_started a#1
  nodes.a: iter 1, started_at @1, status running
  nodes.a.iterations[0]: iter 1, started_at @1, status running
  run: sessions_spawned 1
> node_failed a#1
  nodes.a: completed_at @2, status failed
  nodes.a.iterations[0]: completed_at @2, status failed
> node_started a#2
  nodes.a: no completed_at, iter 2, started_at @3, status running
  nodes.a.iterations[1]: iter 2, started_at @3, status running
  run: sessions_spawned 2
> node_completed a#2
  nodes.a: completed_at @4, completed_iters [2], latest_completed_iter 2, status completed
  nodes.a.iterations[1]: completed_at @4, status completed
> node_invalidated a {"from_lap": 3}
  (derived): invalidated ["a"]
  (laps kept): a [2]
  no nodes.a
  no nodes.a.iterations[0]
  no nodes.a.iterations[1]
> node_completed a#1 {"skipped": true, "source": "auto_skip_unreachable"}
  no (laps kept)
  nodes.a: completed_at @6, completed_iters [2], iter 1, latest_completed_iter 2, pruned true, started_at @6, status skipped, still_delivers true
  nodes.a.iterations[0]: completed_at @6, iter 1, started_at @6, status skipped
> node_completed b#1 {"skipped": true, "source": "auto_skip_unreachable"}
  nodes.b: completed_at @7, completed_iters [1], iter 1, latest_completed_iter 1, pruned true, started_at @7, status skipped
  nodes.b.iterations[0]: completed_at @7, iter 1, started_at @7, status skipped
"#,
    );
}

/// The reopening a Retry begins with takes a node cut short out of the Run: the laps it had completed
/// stay, before the Retry says from which one it plays again and after.
#[test]
fn the_laps_a_reopening_keeps() {
    for cut in ["node_interrupted", "node_stopped"] {
        let mut journal = format!(
            "> run_started\n> node_started a#1\n> node_completed a#1\n> node_started a#2\n> {cut} a#2
> run_interrupted {{\"reason\": \"parked\"}}\n> command_issued {{\"command\": \"reopen_run\"}}"
        );
        for _ in 0..2 {
            let run = run(&journal);
            assert!(!run.nodes.contains_key("a"), "{journal}");
            assert_eq!(run.completed_iters("a"), [1], "{journal}");
            journal += "\n> node_invalidated a {\"from_lap\": 2}";
        }
    }
}

/// A Run that ends before its container is up: nothing prepares it any more, until something does.
#[test]
fn a_run_that_ends_before_its_sandbox_is_up() {
    follow(
        r#"
> run_started {"sandbox": "minimal"}
  (derived): spawn_block "sandbox prep for run run-1 (profile `minimal`) has not started yet: its container does not exist, so no session can be launched yet"
  run: pipeline_name "", run_id run-1, sandbox minimal, started_at @0, status running
  start_node: input_path "_input/output.md", started_at @0
> sandbox_prep_started
  (derived): spawn_block "sandbox prep for run run-1 (profile `minimal`) is still in progress: its container is not up, so no session can be launched yet"
  run: sandbox_prep pending
> run_failed
  (derived): spawn_block "sandbox prep for run run-1 (profile `minimal`) did not finish: its container never came up. Resume or reopen the run to prepare it again"
  run: completed_at @2, sandbox_prep failed, status failed
> command_issued {"command": "reopen_run"}
  run: no completed_at, status running
> sandbox_prep_ready
  no (derived)
  run: sandbox_prep ready
> run_failed
  run: completed_at @5, status failed
"#,
    );
    // Cancelled while it was prepared.
    follow(
        r#"
> run_started {"sandbox": "minimal"}
  (derived): spawn_block "sandbox prep for run run-1 (profile `minimal`) has not started yet: its container does not exist, so no session can be launched yet"
  run: pipeline_name "", run_id run-1, sandbox minimal, started_at @0, status running
  start_node: input_path "_input/output.md", started_at @0
> sandbox_prep_started
  (derived): spawn_block "sandbox prep for run run-1 (profile `minimal`) is still in progress: its container is not up, so no session can be launched yet"
  run: sandbox_prep pending
> run_halted
  (derived): spawn_block "sandbox prep for run run-1 (profile `minimal`) did not finish: its container never came up. Resume or reopen the run to prepare it again"
  run: completed_at @2, sandbox_prep failed, status halted
"#,
    );
    // Cancelled before the preparation said it had started.
    follow(
        r#"
> run_started {"sandbox": "minimal"}
  (derived): spawn_block "sandbox prep for run run-1 (profile `minimal`) has not started yet: its container does not exist, so no session can be launched yet"
  run: pipeline_name "", run_id run-1, sandbox minimal, started_at @0, status running
  start_node: input_path "_input/output.md", started_at @0
> run_halted
  run: completed_at @1, status halted
> sandbox_prep_started
  (derived): spawn_block "sandbox prep for run run-1 (profile `minimal`) did not finish: its container never came up. Resume or reopen the run to prepare it again"
  run: sandbox_prep failed
"#,
    );
}
