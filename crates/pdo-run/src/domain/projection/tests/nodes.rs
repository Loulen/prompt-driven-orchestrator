//! The laps, the waits, the loops and the collections of a Run.

use pretty_assertions::assert_eq;

use super::*;

#[test]
fn laps_waits_and_skips_of_a_node() {
    follow(
        r#"
> run_started {"pipeline_name": "p"}
  run: pipeline_name p, run_id run-1, sandbox off, started_at @0, status running
  start_node: input_path "_input/output.md", started_at @0
> node_started a
  nodes.a: iter 1, started_at @1, status running
  nodes.a.iterations[0]: iter 1, started_at @1, status running
  run: sessions_spawned 1
> node_awaiting_user a#1 {"cause": "children_pending"}
  nodes.a: status awaiting_user
  nodes.a.awaiting: cause children_pending, since @2
  nodes.a.iterations[0]: status awaiting_user
  run: status awaiting_user
> node_resumed a#1
  nodes.a: status running
  no nodes.a.awaiting
  nodes.a.iterations[0]: status running
  run: status running
> node_awaiting_user a#1
  nodes.a: status awaiting_user
  nodes.a.awaiting: cause declared, since @4
  nodes.a.iterations[0]: status awaiting_user
  run: status awaiting_user
> node_awaiting_user a#1 {"cause": "turn_ended", "message": " ", "options": [], "multi": true}
  nodes.a.awaiting: cause turn_ended, since @5
  nodes.a.iterations[0]: open_wait_since @5
> node_failed a#1
  nodes.a: completed_at @6, status failed
  no nodes.a.awaiting
  nodes.a.iterations[0]: completed_at @6, no open_wait_since, status failed, waited_ms 60000
  run: status running
> node_started a#3
  nodes.a: no completed_at, iter 3, started_at @7, status running
  nodes.a.iterations[1]: iter 3, started_at @7, status running
  run: sessions_spawned 2
> node_awaiting_user a#3 {"cause": "harness_dialog", "message": "Trust?", "dialog": {"kind": "trust", "summary": "Trust this folder?", "options": []}}
  (derived): declared_wait true
  nodes.a: status awaiting_user
  nodes.a.awaiting: cause harness_dialog, message "Trust?", since @8
  nodes.a.iterations[1]: open_wait_since @8, status awaiting_user
  run: awaiting_reason "Trust?", status awaiting_user
> node_resumed a#1
> node_completion_released a#1
  nodes.a.iterations[0]: completion_released true, status running
> node_failed a#1
  nodes.a.iterations[0]: completed_at @11, status failed
> node_interrupted a#3 {"reason": "session_died: gone"}
  no (derived)
  nodes.a: failure_reason "session_died: gone", status interrupted
  no nodes.a.awaiting
  nodes.a.iterations[1]: no open_wait_since, status interrupted, waited_ms 240000
  run: awaiting_reason "session_died: gone", awaiting_reason_code session_died
> node_started a#3
  nodes.a: no failure_reason, started_at @13, status running
  nodes.a.iterations[1]: started_at @13, status running, no waited_ms
  run: no awaiting_reason, no awaiting_reason_code, sessions_spawned 3, status running
> node_awaiting_user a#3 {"cause": "declared", "message": "Now?"}
  (derived): declared_wait true
  nodes.a: status awaiting_user
  nodes.a.awaiting: cause declared, message "Now?", since @14
  nodes.a.iterations[1]: open_wait_since @14, status awaiting_user
  run: awaiting_reason "Now?", status awaiting_user
> run_paused
  no (derived)
  run: no awaiting_reason, status paused
> run_resumed
  (derived): declared_wait true
  run: awaiting_reason "Now?", status awaiting_user
> node_completed a#3
  no (derived)
  nodes.a: completed_at @17, completed_iters [3], latest_completed_iter 3, status completed
  no nodes.a.awaiting
  nodes.a.iterations[1]: completed_at @17, no open_wait_since, status completed, waited_ms 180000
  run: no awaiting_reason, status running
> node_started a#2
  nodes.a: no completed_at, started_at @18, status running
  nodes.a.iterations[1]: no completed_at, iter 2, started_at @18, status running, no waited_ms
  nodes.a.iterations[2]: completed_at @17, iter 3, started_at @13, status completed, waited_ms 180000
  run: sessions_spawned 4
> node_completed a#2
  nodes.a: completed_at @19, completed_iters [2,3], status completed
  nodes.a.iterations[1]: completed_at @19, status completed
> node_started a#3
  nodes.a: no completed_at, completed_iters [2], latest_completed_iter 2, started_at @20, status running
  nodes.a.iterations[2]: started_at @20, status running, no waited_ms
  run: sessions_spawned 5
> node_started a#3 {"back": true}
  run: sessions_spawned 6
> node_completed a#3
  nodes.a: completed_at @22, completed_iters [2,3], latest_completed_iter 3, status completed
  nodes.a.iterations[2]: completed_at @22, status completed
> node_completed a#3 {"skipped": true, "source": "skip_node"}
> node_stale a#3
  (derived): stalled true
  nodes.a: completed_iters [2], latest_completed_iter 2, status stale
  nodes.a.iterations[2]: status stale
> node_completed a#3 {"skipped": true, "reason": "by hand"}
  no (derived)
  nodes.a: completed_at @25, completed_iters [2,3], latest_completed_iter 3, status completed
  nodes.a.iterations[2]: completed_at @25, status completed
> node_waiting w#2
  nodes.w: iter 2, status waiting
> node_completed w#2
  nodes.w: completed_at @27, completed_iters [2], latest_completed_iter 2, status completed
  nodes.w.iterations[0]: completed_at @27, iter 2, status completed
> node_completed ghost#1
> node_completed off#1 {"skipped": true, "source": "auto_skip_unreachable", "reason": "unreachable"}
  nodes.off: completed_at @29, completed_iters [1], iter 1, latest_completed_iter 1, pruned true, skip_reason unreachable, started_at @29, status skipped
  nodes.off.iterations[0]: completed_at @29, iter 1, started_at @29, status skipped
> node_completed off#1 {"skipped": true, "source": "auto_skip_unreachable", "reason": "unreachable"}
> node_completed skip {"skipped": true, "source": "skip_node", "reason": "skipped by hand"}
  nodes.skip: completed_at @31, completed_iters [1], iter 1, latest_completed_iter 1, skip_reason "skipped by hand", started_at @31, status skipped
  nodes.skip.iterations[0]: completed_at @31, iter 1, started_at @31, status skipped
> node_waiting off#1
  nodes.off: no pruned, status waiting
> node_started off#1
  nodes.off: no completed_at, no completed_iters, no latest_completed_iter, started_at @33, status running
  nodes.off.iterations[0]: started_at @33, status running
  run: sessions_spawned 7
> node_invalidated off
  (derived): invalidated ["off"]
  no nodes.off
  no nodes.off.iterations[0]
> node_invalidated off
> node_started off#1
  nodes.off: iter 1, started_at @36, status running
  nodes.off.iterations[0]: iter 1, started_at @36, status running
  run: sessions_spawned 8
> node_failed gone#1
> node_stopped gone#1
"#,
    );
    // Two nodes wait: the Run says what one of them asks.
    follow(
        r#"
> run_started
  run: pipeline_name "", run_id run-1, sandbox off, started_at @0, status running
> node_started a#1
  nodes.a: iter 1, started_at @1, status running
  nodes.a.iterations[0]: iter 1, started_at @1, status running
  run: sessions_spawned 1
> node_started b#1
  nodes.b: iter 1, started_at @2, status running
  nodes.b.iterations[0]: iter 1, started_at @2, status running
  run: sessions_spawned 2
> node_awaiting_user a#1 {"cause": "turn_ended"}
  nodes.a: status awaiting_user
  nodes.a.awaiting: cause turn_ended, since @3
  nodes.a.iterations[0]: open_wait_since @3, status awaiting_user
  run: status awaiting_user
> node_awaiting_user b#1 {"cause": "declared", "message": "Which one?"}
  (derived): declared_wait true
  nodes.b: status awaiting_user
  nodes.b.awaiting: cause declared, message "Which one?", since @4
  nodes.b.iterations[0]: open_wait_since @4, status awaiting_user
  run: awaiting_reason "Which one?"
"#,
    );
    // A lap that starts again has to be released again.
    follow(
        r#"
> run_started
  run: pipeline_name "", run_id run-1, sandbox off, started_at @0, status running
> node_started a#1 {"interactive": true}
  nodes.a: iter 1, started_at @1, status running
  nodes.a.iterations[0]: interactive true, iter 1, started_at @1, status running
  run: sessions_spawned 1
> node_completion_released a#1
  nodes.a.iterations[0]: completion_released true
> node_started a#1 {"interactive": true}
  nodes.a: started_at @3
  nodes.a.iterations[0]: no completion_released, started_at @3
  run: sessions_spawned 2
"#,
    );
}

#[test]
fn a_run_that_waits_for_its_started_nodes_past_end() {
    follow(
        r#"
> run_started {"pipeline_name": "p", "wait_for_started_nodes": true,
>   "node_defs": [{"id": "end", "node_type": "end", "inputs": [], "outputs": []}, {"id": "a", "node_type": "agent", "inputs": [], "outputs": []},
>     {"id": "side", "node_type": "agent", "on_demand": true, "inputs": [], "outputs": []}, {"id": "start", "node_type": "start", "inputs": [], "outputs": []}],
>   "edges": [{"source_node": "start", "source_port": "user_prompt", "target_node": "a", "target_port": "in"}, {"source_node": "a", "source_port": "out", "target_node": "end", "target_port": "result"},
>     {"source_node": "side", "source_port": "out", "target_node": "end", "target_port": "result"}]}
  edges[0]: source_node start, source_port user_prompt, target_node a, target_port in
  edges[1]: source_node a, source_port out, target_node end, target_port result
  edges[2]: source_node side, source_port out, target_node end, target_port result
  end_node: id end
  node_defs[0]: id end, node_type end
  node_defs[1]: id a, node_type agent
  node_defs[2]: id side, node_type agent, on_demand true
  node_defs[3]: id start, node_type start
  run: pipeline_name p, run_id run-1, sandbox off, started_at @0, status running, wait_for_started_nodes true
  start_node: input_path "_input/output.md", started_at @0, target_node_ids ["a"]
> node_started a#1
  nodes.a: iter 1, started_at @1, status running
  nodes.a.iterations[0]: iter 1, started_at @1, status running
  run: sessions_spawned 1
> node_started long#1
  nodes.long: iter 1, started_at @2, status running
  nodes.long.iterations[0]: iter 1, started_at @2, status running
  run: sessions_spawned 2
> node_completed a#1
  nodes.a: completed_at @3, completed_iters [1], latest_completed_iter 1, status completed
  nodes.a.iterations[0]: completed_at @3, status completed
  run: waiting_for_started_nodes 1
> node_started side#1
  nodes.side: iter 1, started_at @4, status running
  nodes.side.iterations[0]: iter 1, started_at @4, status running
  run: sessions_spawned 3, no waiting_for_started_nodes
> node_completed side#1
  nodes.side: completed_at @5, completed_iters [1], latest_completed_iter 1, status completed
  nodes.side.iterations[0]: completed_at @5, status completed
  run: waiting_for_started_nodes 1
> node_completed long#1
  nodes.long: completed_at @6, completed_iters [1], latest_completed_iter 1, status completed
  nodes.long.iterations[0]: completed_at @6, status completed
  run: no waiting_for_started_nodes
"#,
    );
}

#[test]
fn loops_collections_and_switches() {
    follow(
        r#"
> run_started {"pipeline_name": "p"}
  run: pipeline_name p, run_id run-1, sandbox off, started_at @0, status running
  start_node: input_path "_input/output.md", started_at @0
> loop_break_received {"loop_node_id": "fix"}
> loop_iter_started {"loop_node_id": "fix"}
  (derived): open_regions ["fix"]
  loop_states.fix: current_iter 1, max_iter 5
> loop_iter_started {"loop_node_id": "fix", "iter": 2, "max_iter": 3}
  loop_states.fix: current_iter 2, max_iter 3
> loop_max_reached {"loop_node_id": "fix"}
> loop_break_received {"loop_node_id": "fix"}
  loop_states.fix: break_received true
> loop_done {"loop_node_id": "fix"}
  no (derived)
  loop_states.fix: done true
> loop_done {"loop_node_id": "other"}
> for_each_started {"foreach_node_id": "each", "total_items": 3}
  (derived): open_regions ["each"]
  foreach_states.each: total_items 3
> for_each_started {"foreach_node_id": "each", "total_items": 9}
> for_each_break_received {"foreach_node_id": "each"}
  foreach_states.each: break_received true
> for_each_done {"foreach_node_id": "each"}
  no (derived)
  foreach_states.each: done true
> for_each_empty {"foreach_node_id": "none"}
  foreach_states.none: done true
> collection_started {"region_id": "fan", "entry": "w", "members": ["w", "x"], "total_items": 2}
  (derived): open_regions ["fan"]
  collection_states.fan: entry w, members ["w","x"], total_items 2
> collection_started {"region_id": "fan", "entry": "z", "total_items": 5}
> collection_done {"region_id": "fan"}
  no (derived)
  collection_states.fan: done true
> collection_started {"region_id": "bare"}
  (derived): open_regions ["bare"]
  collection_states.bare: entry ""
> collection_empty {"region_id": "none"}
  collection_states.none: done true, entry ""
> collection_started {"totally": "unrelated"}
> switch_routed {"node_id": "sw", "chosen_branch": "pass"}
  nodes.sw: completed_at @19, completed_iters [1], iter 1, latest_completed_iter 1, started_at @19, status completed
  nodes.sw.iterations[0]: completed_at @19, iter 1, started_at @19, status completed
  switch_states.sw: chosen_branch pass, evaluated_at @19
> switch_routed {"node_id": "sw"}
  nodes.sw: completed_at @20
  nodes.sw.iterations[0]: completed_at @20, started_at @20
  switch_states.sw: chosen_branch default, evaluated_at @20
> switch_routed sw#2 {"node_id": "sw", "chosen_branch": "fail"}
  nodes.sw: completed_at @21, completed_iters [1,2], iter 2, latest_completed_iter 2
  nodes.sw.iterations[1]: completed_at @21, iter 2, started_at @21, status completed
  switch_states.sw: chosen_branch fail, evaluated_at @21
> command_issued {"command": "end_region", "region_id": "bounded"}
  loop_states.bounded: current_iter 1, done true
> loop_iter_started {"loop_node_id": "late", "iter": 1, "max_iter": 4}
  (derived): open_regions ["bare","late"]
  loop_states.late: current_iter 1, max_iter 4
> command_issued {"command": "end_region", "region_id": "late"}
  (derived): open_regions ["bare"]
  loop_states.late: done true
> command_issued {"command": "set_region_max_iter", "region_id": "late", "max_iter": 9}
  region_max_iter_overrides: late 9
> command_issued {"command": "set_region_max_iter", "region_id": "late", "max_iter": 0}
> command_issued {"command": "set_region_max_iter", "region_id": "late", "max_iter": 7}
  region_max_iter_overrides: late 7
> command_issued {"command": "set_region_max_iter", "region_id": "late", "max_iter": 8}
  region_max_iter_overrides: late 8
> command_issued {"command": "set_region_max_cost", "region_id": "late", "max_cost_usd": 2.5}
  region_max_cost_overrides: late 2.5
> command_issued {"command": "set_region_max_cost", "region_id": "late", "max_cost_usd": -1}
> command_issued {"command": "set_region_max_cost", "region_id": "late", "max_cost_usd": "9"}
> command_issued {"command": "set_region_max_cost", "region_id": "late", "max_cost_usd": 4}
  region_max_cost_overrides: late 4.0
> command_issued {"command": "set_region_max_cost", "region_id": "late", "max_cost_usd": 0}
> command_issued {"command": "set_region_max_cost", "region_id": "late"}
> command_issued {"command": "force_route", "from": "a", "target": "b"}
  forced_routes: a b
> command_issued {"command": "force_route", "from": "a", "target": "c"}
  forced_routes: a c
> command_issued {"command": "force_route", "from": "a"}
> command_issued {"command": "extend_cycle", "node_id": "a", "additional_iter": 2}
> command_issued {"command": "unheard_of"}
> command_issued
> merge_resolver_started m#1
> merge_resolver_completed m#1
> merge_resolver_failed m#1
"#,
    );
    // A cap that is lifted is null on the wire, which the journal leaves out.
    let lifted = r#"
> run_started {"pipeline_name": "p"}
> command_issued {"command": "set_region_max_cost", "region_id": "r", "max_cost_usd": null}
"#;
    let wire = serde_json::to_value(run(lifted)).unwrap();
    assert_eq!(wire["region_max_cost_overrides"], json!({ "r": null }));
}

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
  nodes.a.iterations[0]: status interrupted
> node_interrupted a#2 {"reason": "boot_recovery: its session is gone"}
  nodes.a: failure_reason "boot_recovery: its session is gone", status interrupted
  nodes.a.iterations[1]: status interrupted
  run: awaiting_reason "boot_recovery: its session is gone", awaiting_reason_code boot_recovery, status awaiting_user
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
  nodes.b.iterations[0]: status interrupted
> node_interrupted b#2 {"reason": "boot_recovery: its session is gone"}
  nodes.b: failure_reason "boot_recovery: its session is gone", status interrupted
  nodes.b.iterations[1]: status interrupted
  run: awaiting_reason "boot_recovery: its session is gone", awaiting_reason_code boot_recovery, status awaiting_user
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
