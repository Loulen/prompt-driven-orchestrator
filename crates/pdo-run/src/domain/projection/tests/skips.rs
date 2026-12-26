//! The nodes and the laps the operator gives up on once they ended (CORE-658).

use super::*;

/// The operator's skip of a node that ended without its result reads skipped, with its reason
/// (CORE-658). That of a node that runs or failed reads completed.
#[test]
fn a_node_that_ended_then_was_skipped_by_hand() {
    follow(
        r#"
> run_started
  run: pipeline_name "", run_id run-1, sandbox off, started_at @0, status running
> node_started stopped#1
  nodes.stopped: iter 1, started_at @1, status running
  nodes.stopped.iterations[0]: iter 1, started_at @1, status running
  run: sessions_spawned 1
> node_stopped stopped#1 {"reason": "why it ended", "missing": ["out"]}
  nodes.stopped: completed_at @2, failure_reason "why it ended", status stopped
  nodes.stopped.iterations[0]: completed_at @2, status stopped
> node_completed stopped#1 {"source": "skip_node", "skipped": true, "reason": "skipped locally by operator"}
  nodes.stopped: completed_at @3, completed_iters [1], no failure_reason, latest_completed_iter 1, skip_reason "skipped locally by operator", status skipped
  nodes.stopped.iterations[0]: completed_at @3, status skipped
> node_started died#1
  nodes.died: iter 1, started_at @4, status running
  nodes.died.iterations[0]: iter 1, started_at @4, status running
  run: sessions_spawned 2
> node_interrupted died#1 {"reason": "why it ended", "missing": ["out"]}
  nodes.died: failure_reason "why it ended", missing_outputs ["out"], status interrupted
  nodes.died.iterations[0]: status interrupted
  run: awaiting_reason "why it ended", status awaiting_user
> node_completed died#1 {"source": "skip_node", "skipped": true, "reason": "skipped locally by operator"}
  nodes.died: completed_at @6, completed_iters [1], no failure_reason, latest_completed_iter 1, no missing_outputs, skip_reason "skipped locally by operator", status skipped
  nodes.died.iterations[0]: completed_at @6, status skipped
  run: no awaiting_reason, status running
> node_interrupted unborn#1 {"reason": "spawn_aborted: no binary"}
  nodes.unborn: failure_reason "spawn_aborted: no binary", iter 1, status interrupted
  run: awaiting_reason "spawn_aborted: no binary", awaiting_reason_code spawn_aborted, status awaiting_user
> node_completed unborn#1 {"source": "skip_node", "skipped": true, "reason": "skipped locally by operator"}
  nodes.unborn: completed_at @8, completed_iters [1], no failure_reason, latest_completed_iter 1, skip_reason "skipped locally by operator", status skipped
  nodes.unborn.iterations[0]: completed_at @8, iter 1, status skipped
  run: no awaiting_reason, no awaiting_reason_code, status running
> node_completed unborn#1 {"source": "skip_node", "skipped": true, "reason": "skipped locally by operator"}
> node_started again#1
  nodes.again: iter 1, started_at @10, status running
  nodes.again.iterations[0]: iter 1, started_at @10, status running
  run: sessions_spawned 3
> node_stopped again#1
  nodes.again: completed_at @11, status stopped
  nodes.again.iterations[0]: completed_at @11, status stopped
> node_started again#2
  nodes.again: no completed_at, iter 2, started_at @12, status running
  nodes.again.iterations[1]: iter 2, started_at @12, status running
  run: sessions_spawned 4
> node_completed again#1 {"source": "skip_node", "skipped": true, "reason": "skipped locally by operator"}
  nodes.again: completed_iters [1], latest_completed_iter 1
  nodes.again.iterations[0]: completed_at @13, status skipped
> node_completed again#2 {"source": "skip_node", "skipped": true, "reason": "skipped locally by operator"}
  nodes.again: completed_at @14, completed_iters [1,2], latest_completed_iter 2, status completed
  nodes.again.iterations[1]: completed_at @14, status completed
> node_started failed#1
  nodes.failed: iter 1, started_at @15, status running
  nodes.failed.iterations[0]: iter 1, started_at @15, status running
  run: sessions_spawned 5
> node_failed failed#1
  nodes.failed: completed_at @16, status failed
  nodes.failed.iterations[0]: completed_at @16, status failed
> node_completed failed#1 {"source": "skip_node", "skipped": true, "reason": "skipped locally by operator"}
  nodes.failed: completed_at @17, completed_iters [1], latest_completed_iter 1, status completed
  nodes.failed.iterations[0]: completed_at @17, status completed
"#,
    );
}

/// Each lap of a collection waits for its own gesture, and the Run for the last one of them.
#[test]
fn a_lap_of_a_collection_skipped_by_hand() {
    follow(
        r#"
> run_started
  run: pipeline_name "", run_id run-1, sandbox off, started_at @0, status running
> collection_started {"region_id": "one", "entry": "a", "members": ["a"], "total_items": 2, "items": ["x", "y"]}
  (derived): open_regions ["one"]
  collection_states.one: entry a, members ["a"], total_items 2
> node_started a#1
  nodes.a: iter 1, started_at @2, status running
  nodes.a.iterations[0]: iter 1, started_at @2, status running
  run: sessions_spawned 1
> node_started a#2
  nodes.a: iter 2, started_at @3
  nodes.a.iterations[1]: iter 2, started_at @3, status running
  run: sessions_spawned 2
> node_stopped a#2
  nodes.a: completed_at @4, status stopped
  nodes.a.iterations[1]: completed_at @4, status stopped
> node_completed a#1
  nodes.a: completed_at @5, completed_iters [1], latest_completed_iter 1, status completed
  nodes.a.iterations[0]: completed_at @5, status completed
> node_completed a#2 {"source": "skip_node", "skipped": true, "reason": "skipped locally by operator"}
  nodes.a: completed_at @6, completed_iters [1,2], latest_completed_iter 2, skip_reason "skipped locally by operator", status skipped
  nodes.a.iterations[1]: completed_at @6, status skipped
> collection_started {"region_id": "two", "entry": "b", "members": ["b"], "total_items": 2, "items": ["x", "y"]}
  (derived): open_regions ["one","two"]
  collection_states.two: entry b, members ["b"], total_items 2
> node_started b#1
  nodes.b: iter 1, started_at @8, status running
  nodes.b.iterations[0]: iter 1, started_at @8, status running
  run: sessions_spawned 3
> node_started b#2
  nodes.b: iter 2, started_at @9
  nodes.b.iterations[1]: iter 2, started_at @9, status running
  run: sessions_spawned 4
> node_stopped b#2
  nodes.b: completed_at @10, status stopped
  nodes.b.iterations[1]: completed_at @10, status stopped
> node_completed b#2 {"source": "skip_node", "skipped": true, "reason": "skipped locally by operator"}
  nodes.b: completed_at @11, completed_iters [2], latest_completed_iter 2, skip_reason "skipped locally by operator", status skipped
  nodes.b.iterations[1]: completed_at @11, status skipped
> node_completed b#1
  nodes.b: completed_at @12, completed_iters [1,2], no skip_reason, status completed
  nodes.b.iterations[0]: completed_at @12, status completed
"#,
    );
    follow(
        r#"
> run_started
  run: pipeline_name "", run_id run-1, sandbox off, started_at @0, status running
> collection_started {"region_id": "one", "entry": "a", "members": ["a"], "total_items": 2, "items": ["x", "y"]}
  (derived): open_regions ["one"]
  collection_states.one: entry a, members ["a"], total_items 2
> node_started a#1
  nodes.a: iter 1, started_at @2, status running
  nodes.a.iterations[0]: iter 1, started_at @2, status running
  run: sessions_spawned 1
> node_started a#2
  nodes.a: iter 2, started_at @3
  nodes.a.iterations[1]: iter 2, started_at @3, status running
  run: sessions_spawned 2
> node_interrupted a#1 {"reason": "boot_recovery: its session is gone"}
  nodes.a: failure_reason "boot_recovery: its session is gone", status interrupted
  nodes.a.iterations[0]: status interrupted
  run: awaiting_reason "boot_recovery: its session is gone", awaiting_reason_code boot_recovery, status awaiting_user
> node_interrupted a#2 {"reason": "boot_recovery: its session is gone"}
  nodes.a.iterations[1]: status interrupted
> node_completed a#1 {"source": "skip_node", "skipped": true, "reason": "skipped locally by operator"}
  nodes.a: completed_iters [1], latest_completed_iter 1
  nodes.a.iterations[0]: completed_at @6, status skipped
> node_completed a#2 {"source": "skip_node", "skipped": true, "reason": "skipped locally by operator"}
  nodes.a: completed_at @7, completed_iters [1,2], no failure_reason, latest_completed_iter 2, skip_reason "skipped locally by operator", status skipped
  nodes.a.iterations[1]: completed_at @7, status skipped
  run: no awaiting_reason, no awaiting_reason_code, status running
> collection_started {"region_id": "two", "entry": "b", "members": ["b"], "total_items": 2, "items": ["x", "y"]}
  (derived): open_regions ["one","two"]
  collection_states.two: entry b, members ["b"], total_items 2
> node_started b#1
  nodes.b: iter 1, started_at @9, status running
  nodes.b.iterations[0]: iter 1, started_at @9, status running
  run: sessions_spawned 3
> node_started b#2
  nodes.b: iter 2, started_at @10
  nodes.b.iterations[1]: iter 2, started_at @10, status running
  run: sessions_spawned 4
> node_interrupted b#1 {"reason": "boot_recovery: its session is gone"}
  nodes.b: failure_reason "boot_recovery: its session is gone", status interrupted
  nodes.b.iterations[0]: status interrupted
  run: awaiting_reason "boot_recovery: its session is gone", awaiting_reason_code boot_recovery, status awaiting_user
> node_interrupted b#2 {"reason": "boot_recovery: its session is gone"}
  nodes.b.iterations[1]: status interrupted
> node_completed b#2 {"source": "skip_node", "skipped": true, "reason": "skipped locally by operator"}
  nodes.b: completed_iters [2], latest_completed_iter 2
  nodes.b.iterations[1]: completed_at @13, status skipped
> node_completed b#1 {"source": "skip_node", "skipped": true, "reason": "skipped locally by operator"}
  nodes.b: completed_at @14, completed_iters [1,2], no failure_reason, skip_reason "skipped locally by operator", status skipped
  nodes.b.iterations[0]: completed_at @14, status skipped
  run: no awaiting_reason, no awaiting_reason_code, status running
"#,
    );
}
