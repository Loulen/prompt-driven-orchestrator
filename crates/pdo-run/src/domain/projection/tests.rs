//! The projection told as journals (`domain/journal.rs`): each event, then everything it changed.
//! What an event does in each status is a table.

use crate::domain::event::{Event, EventKind};
use crate::domain::journal::{events, follow, run};
use crate::domain::projection::*;
use crate::domain::state::*;
use pretty_assertions::{assert_eq, assert_str_eq};
use serde_json::json;

#[test]
fn a_run_from_its_launch_to_its_archive() {
    follow(
        r#"
> run_started {"pipeline_name": "review", "pipeline_id": "rv", "pipeline_version": {"number": 3, "title": "Shorter"},
>   "name": "Fix login", "input": "The login fails", "variables": {"LAPS": 2}, "wait_for_started_nodes": true,
>   "target_repo": "/src/app", "run_dir": "/runs/run-1", "source_branch": "main", "fork_sha": "abc123",
>   "target_repos": [{"repo": "/src/lib", "alias": "lib", "sha": "def456", "base_branch": "dev", "read_only": true}],
>   "source_fetch_error": {"kind": "auth", "message": " denied "},
>   "sandbox": "full", "sandbox_entries": [".gitconfig"], "sandbox_env": {"CI": "1"},
>   "sandbox_image": {"kind": "registry", "ref": "acme/agent:1"},
>   "harness": "claude", "agent_choice": {"mode": "profile", "profile_id": "cheap"}, "skills": [{"id": "s1", "name": "Review"}],
>   "auto_fail": true, "triggered_by": "t1", "created_by": {"kind": "local_operator"},
>   "trigger_editor": {"kind": "identified", "namespace": "sso", "id": "u1"},
>   "provenance": {"label": "Issue 1", "link": "https://x.test/1", "extension": "issues"},
>   "parent_run_id": "run-0", "parent_node_id": "boss", "project_id": "p1",
>   "image_filenames": ["ui.png"], "file_filenames": ["spec.pdf", 3],
>   "node_defs": [{"id": "start", "node_type": "start", "inputs": [], "outputs": [{"name": "user_prompt", "side": "right"}]},
>     {"id": "end", "node_type": "end", "inputs": [{"name": "result"}, {"name": "notes"}], "outputs": []},
>     {"id": "plan", "node_type": "agent", "inputs": [], "outputs": [{"name": "out"}]},
>     {"id": "build", "node_type": "agent", "isolated_worktree": true, "inputs": [], "outputs": []}],
>   "provisioning_rules": [{"scope": "instance"}],
>   "edges": [{"source_node": "start", "source_port": "out", "target_node": "plan", "target_port": "in"},
>     {"source_node": "plan", "source_port": "out", "target_node": "end", "target_port": "result"}]}
  (derived): spawn_block "sandbox prep for run run-1 (profile `full`) has not started yet: its container does not exist, so no session can be launched yet"
  agent_choice: mode profile, profile_id cheap
  created_by: kind local_operator
  edges[0]: source_node start, source_port out, target_node plan, target_port in
  edges[1]: source_node plan, source_port out, target_node end, target_port result
  end_node: id end
  end_node.ports[0]: port_name result, status pending
  end_node.ports[1]: port_name notes, status pending
  node_defs[0]: id start, node_type start
  node_defs[0].outputs[0]: name user_prompt
  node_defs[1]: id end, node_type end
  node_defs[1].inputs[0]: name result
  node_defs[1].inputs[1]: name notes
  node_defs[2]: id plan, node_type agent
  node_defs[2].outputs[0]: name out
  node_defs[3]: id build, isolated_worktree true, node_type agent
  pipeline_version: number 3, title Shorter
  provenance: extension issues, label "Issue 1", link https://x.test/1
  provisioning_rules[0]: scope instance
  run: auto_fail true, fork_sha abc123, harness claude, input "The login fails", name "Fix login", parent_node_id boss, parent_run_id run-0, pipeline_id rv, pipeline_name review, project_id p1, run_dir /runs/run-1, run_id run-1, sandbox full, sandbox_entries [".gitconfig"], source_branch main, started_at @0, status running, target_repo /src/app, triggered_by t1, wait_for_started_nodes true
  sandbox_env: CI "1"
  sandbox_image: kind registry, ref acme/agent:1
  skills[0]: id s1, name Review
  source_fetch_error: kind auth, message denied
  start_node: input_files ["spec.pdf"], input_images ["ui.png"], input_path "_input/output.md", started_at @0, target_node_ids ["plan"]
  target_repos[0]: alias lib, base_branch dev, read_only true, repo /src/lib, sha def456
  trigger_editor: id u1, kind identified, namespace sso
  variables: LAPS 2
> sandbox_prep_started
  (derived): spawn_block "sandbox prep for run run-1 (profile `full`) is still in progress: its container is not up, so no session can be launched yet"
  run: sandbox_prep pending
> sandbox_prep_ready
  no (derived)
  run: sandbox_prep ready
> run_repos_edited {"target_repos": "unreadable"}
> node_waiting plan#1
  nodes.plan: iter 1, status waiting
> node_started plan#1 {"harness": "claude", "model": "opus", "effort": "high", "agent_tier": "actor", "agent_profile_id": "cheap",
>   "agent_custom": true, "interactive": true, "isolated_worktree": false, "skills": [{"id": "s1", "name": "Review", "tiers": ["run"]}],
>   "missing_skills": [{"id": "s9", "name": "Gone", "tiers": ["node"]}], "skipped_skills": [{"id": "s2", "name": "Taken", "reason": "exists"}],
>   "declared_env": [{"name": "TOKEN", "value": null, "layer": "run", "secret": true}]}
  nodes.plan: harness claude, started_at @5, status running
  nodes.plan.agent: custom true, effort high, model opus, profile_id cheap, tier actor
  nodes.plan.declared_env[0]: layer run, name TOKEN, secret true
  nodes.plan.iterations[0]: interactive true, iter 1, started_at @5, status running
  nodes.plan.missing_skills[0]: id s9, name Gone, tiers ["node"]
  nodes.plan.skills[0]: id s1, name Review, tiers ["run"]
  nodes.plan.skipped_skills[0]: id s2, name Taken, reason exists
  run: sessions_spawned 1
> node_awaiting_user plan#1 {"cause": "declared", "message": "Which one?", "options": ["a", "b"], "multi": true}
  (derived): declared_wait true
  nodes.plan: status awaiting_user
  nodes.plan.awaiting: cause declared, message "Which one?", multi true, options ["a","b"], since @6
  nodes.plan.iterations[0]: open_wait_since @6, status awaiting_user
  run: awaiting_reason "Which one?", status awaiting_user
> node_taken_over plan#1
> node_typed plan#1
> node_awaiting_user plan#1 {"cause": "declared", "message": "Really?"}
  nodes.plan.awaiting: message "Really?", no multi, no options, since @9
  run: awaiting_reason "Really?"
> node_resumed plan#1
  no (derived)
  nodes.plan: status running
  no nodes.plan.awaiting
  nodes.plan.iterations[0]: no open_wait_since, status running, waited_ms 240000
  run: no awaiting_reason, status running
> frontmatter_retry_pending plan#1
  nodes.plan: frontmatter_retries 1
> node_awaiting_user plan#1 {"reason": "completion_not_released"}
  nodes.plan: status awaiting_user
  nodes.plan.awaiting: cause completion_not_released, since @12
  nodes.plan.iterations[0]: open_wait_since @12, status awaiting_user
  run: status awaiting_user
> node_completion_released plan#1
  nodes.plan: status running
  no nodes.plan.awaiting
  nodes.plan.iterations[0]: completion_released true, no open_wait_since, status running, waited_ms 300000
  run: status running
> node_delivered plan#1 {"before": "a1", "after": "b2"}
  nodes.plan.delivery: after b2, before a1
> node_blocked_on_limit plan#1
> node_auto_complete_observed plan#1
> merge_conflict_detected plan#1
> merge_resolved_in_node_favour plan#1
> run_renamed {"name": "Fix the login"}
  run: name "Fix the login"
> run_repos_edited {"target_repos": []}
  no target_repos[0]
> node_started build#1
  nodes.build: iter 1, started_at @21, status running
  nodes.build.iterations[0]: iter 1, started_at @21, status running
  run: sessions_spawned 2
> node_auto_completed plan#1
  nodes.plan: completed_at @22, completed_iters [1], latest_completed_iter 1, status completed
  nodes.plan.iterations[0]: completed_at @22, status completed
  run: waiting_for_started_nodes 1
> node_completed build#1
  nodes.build: completed_at @23, completed_iters [1], latest_completed_iter 1, status completed
  nodes.build.iterations[0]: completed_at @23, status completed
  run: no waiting_for_started_nodes
> run_completed
  end_node.ports[0]: fired_at @24, status received
  end_node.ports[1]: fired_at @24, status received
  run: completed_at @24, status completed
> pipeline_modified
> pipeline_lint
> manager_started
> manager_stopped
> run_repos_edited {"target_repos": [{"repo": "/src/late", "alias": "late", "sha": "0a1b2c"}]}
> review_comment_sent {"id": "rc1", "path": "a.rs", "side": "new", "line": 3, "from_ref": "fork", "to_ref": "tip", "text": "why?",
>   "excerpt": "x", "author": "user", "sent_at": "now", "batch_id": "b1"}
  review_comments[0]: author user, batch_id b1, excerpt x, from_ref fork, id rc1, line 3, path a.rs, sent_at now, side new, status sent, text "why?", to_ref tip
> review_comment_replied {"id": "rc1", "author": "manager", "text": "fixed"}
  review_comments[0].replies[0]: at @31, author manager, text fixed
> review_comment_resolved {"id": "rc1"}
  review_comments[0]: resolved_at @32, resolved_by user, status resolved
> review_comment_reopened {"id": "rc1"}
  review_comments[0]: reopened_at @33, reopened_by user, no resolved_at, no resolved_by, status sent
> run_archive_incomplete {"cause": "busy", "left_on_disk": ["/runs/run-1"], "bytes_left": 12}
  archive_incomplete: at @34, bytes_left 12, cause busy, left_on_disk ["/runs/run-1"]
> run_archived
  no end_node
  no end_node.ports[0]
  no end_node.ports[1]
  run: status archived
  no start_node
> run_teardown_done
  no archive_incomplete
"#,
    );
}

#[test]
fn a_run_parked_on_an_incident_then_reopened() {
    follow(
        r#"
> run_started {"pipeline_name": "p", "node_defs": [{"id": "end", "node_type": "end", "inputs": [{"name": "result"}], "outputs": []}]}
  end_node: id end
  end_node.ports[0]: port_name result, status pending
  node_defs[0]: id end, node_type end
  node_defs[0].inputs[0]: name result
  run: pipeline_name p, run_id run-1, sandbox off, started_at @0, status running
  start_node: input_path "_input/output.md", started_at @0, target_node_ids ["end"]
> node_started a#1
  nodes.a: iter 1, started_at @1, status running
  nodes.a.iterations[0]: iter 1, started_at @1, status running
  run: sessions_spawned 1
> node_started b#1
  nodes.b: iter 1, started_at @2, status running
  nodes.b.iterations[0]: iter 1, started_at @2, status running
  run: sessions_spawned 2
> node_failed a#1 {"reason": "output validation failed", "violations": [{"field": "verdict", "reason": "not allowed"}], "missing": ["log"]}
  nodes.a: completed_at @3, failure_reason "output validation failed", missing_outputs ["log"], status failed
  nodes.a.frontmatter_violations[0]: field verdict, reason "not allowed"
  nodes.a.iterations[0]: completed_at @3, status failed
> node_started a#2 {"harness": ""}
  nodes.a: no completed_at, no failure_reason, iter 2, no missing_outputs, started_at @4, status running
  no nodes.a.frontmatter_violations[0]
  nodes.a.iterations[1]: iter 2, started_at @4, status running
  run: sessions_spawned 3
> node_failed a#1 {"reason": "late"}
  nodes.a.iterations[0]: completed_at @5
> node_failed a#2 {"reason": "script failed", "detail": {"violations": [{"field": "score"}], "missing": ["out"]}}
  nodes.a: completed_at @6, failure_reason "script failed", missing_outputs ["out"], status failed
  nodes.a.frontmatter_violations[0]: field score
  nodes.a.iterations[1]: completed_at @6, status failed
> node_started a#3
  nodes.a: no completed_at, no failure_reason, iter 3, no missing_outputs, started_at @7, status running
  no nodes.a.frontmatter_violations[0]
  nodes.a.iterations[2]: iter 3, started_at @7, status running
  run: sessions_spawned 4
> node_failed a#3 {"reason": "conflict", "detail": "CONFLICT in shared.txt"}
  nodes.a: completed_at @8, failure_reason conflict, status failed
  nodes.a.iterations[2]: completed_at @8, status failed
> node_interrupted b#1 {"reason": "session_died: its session is gone", "missing": ["out"], "detail": {"violations": [{"field": "score"}]}}
  nodes.b: failure_reason "session_died: its session is gone", missing_outputs ["out"], status interrupted
  nodes.b.frontmatter_violations[0]: field score
  nodes.b.iterations[0]: status interrupted
  run: awaiting_reason "session_died: its session is gone", awaiting_reason_code session_died, status awaiting_user
> node_interrupted never#2 {"reason": "no code here", "violations": [{"field": "x"}], "detail": {"missing": ["y"]}}
  nodes.never: failure_reason "no code here", iter 2, missing_outputs ["y"], status interrupted
  nodes.never.frontmatter_violations[0]: field x
> node_interrupted a#2 {"reason": "older"}
  nodes.a.iterations[1]: status interrupted
> run_resumed
> command_issued {"command": "reopen_run"}
> node_started b#2
  nodes.b: no failure_reason, iter 2, no missing_outputs, started_at @14, status running
  no nodes.b.frontmatter_violations[0]
  nodes.b.iterations[1]: iter 2, started_at @14, status running
  run: awaiting_reason "no code here", no awaiting_reason_code, sessions_spawned 5
> node_stopped b#2 {"reason": "killed"}
  nodes.b: completed_at @15, failure_reason killed, status stopped
  nodes.b.iterations[1]: completed_at @15, status stopped
> node_started s#1
  nodes.s: iter 1, started_at @16, status running
  nodes.s.iterations[0]: iter 1, started_at @16, status running
  run: sessions_spawned 6
> node_stopped s#1
  nodes.s: completed_at @17, status stopped
  nodes.s.iterations[0]: completed_at @17, status stopped
> collection_started {"region_id": "fan", "entry": "s", "total_items": 2}
  (derived): open_regions ["fan"]
  collection_states.fan: entry s, members ["s"], total_items 2
> run_interrupted {"reason": "region_exhausted: fan has no lap left", "region_id": "fan"}
  (derived): parked_by_routing true
  run: awaiting_reason "region_exhausted: fan has no lap left", awaiting_reason_code region_exhausted, awaiting_region_id fan
> command_issued {"command": "resume_run"}
  (derived): no parked_by_routing
  no nodes.b
  no nodes.b.iterations[0]
  no nodes.b.iterations[1]
  no nodes.never
  no nodes.never.frontmatter_violations[0]
  run: no awaiting_reason, no awaiting_reason_code, no awaiting_region_id, status running
> run_interrupted {"reason": " still nothing ", "reason_code": "run_stalled"}
  run: awaiting_reason "still nothing", awaiting_reason_code run_stalled, status awaiting_user
> run_resumed
  run: no awaiting_reason, no awaiting_reason_code
> node_started c
  nodes.c: iter 1, started_at @23, status running
  nodes.c.iterations[0]: iter 1, started_at @23, status running
  run: sessions_spawned 7
> node_stale c
  nodes.c: status stale
  nodes.c.iterations[0]: status stale
> run_failed {"reason": " budget "}
  run: completed_at @25, failure_reason budget, status failed
> command_issued {"command": "reopen_run"}
  (derived): stalled true
  run: no completed_at, no failure_reason, status running
> run_failed {"reason": "  "}
  (derived): no stalled
  run: completed_at @27, status failed
> command_issued {"command": "reopen_run"}
  (derived): stalled true
  run: no completed_at, status running
> run_skipped {"reason": "nothing to do"}
  (derived): no stalled
  run: completed_at @29, failure_reason "nothing to do", status skipped
> command_issued {"command": "reopen_run"}
  (derived): stalled true
  run: no completed_at, no failure_reason, status running
> run_halted {"reason": "stop", "message": "stopped by hand"}
  (derived): no stalled
  end_node.ports[0]: fired_at @31, reason "stopped by hand", status received
  run: completed_at @31, failure_reason "stopped by hand", status halted
> run_resumed
  run: no failure_reason
> run_interrupted {"reason": "too late"}
> run_archived
  no end_node
  no end_node.ports[0]
  run: status archived
  no start_node
> command_issued {"command": "reopen_run"}
"#,
    );
}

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
> node_interrupted a#3 {"reason": "session_died: gone"}
  no (derived)
  nodes.a: failure_reason "session_died: gone", status interrupted
  no nodes.a.awaiting
  nodes.a.iterations[1]: no open_wait_since, status interrupted, waited_ms 180000
  run: awaiting_reason "session_died: gone", awaiting_reason_code session_died
> node_started a#3 {"back": true}
  nodes.a: no failure_reason, status running
  nodes.a.iterations[1]: status running, no waited_ms
  run: no awaiting_reason, no awaiting_reason_code, sessions_spawned 3, status running
> node_awaiting_user a#3 {"cause": "declared", "message": "Now?"}
  (derived): declared_wait true
  nodes.a: status awaiting_user
  nodes.a.awaiting: cause declared, message "Now?", since @13
  nodes.a.iterations[1]: open_wait_since @13, status awaiting_user
  run: awaiting_reason "Now?", status awaiting_user
> run_paused
  no (derived)
  run: no awaiting_reason, status paused
> run_resumed
  (derived): declared_wait true
  run: awaiting_reason "Now?", status awaiting_user
> node_completed a#3
  no (derived)
  nodes.a: completed_at @16, completed_iters [3], latest_completed_iter 3, status completed
  no nodes.a.awaiting
  nodes.a.iterations[1]: completed_at @16, no open_wait_since, status completed, waited_ms 180000
  run: no awaiting_reason, status running
> node_started a#2
  nodes.a: no completed_at, started_at @17, status running
  nodes.a.iterations[1]: no completed_at, iter 2, started_at @17, status running, no waited_ms
  nodes.a.iterations[2]: completed_at @16, iter 3, started_at @7, status completed, waited_ms 180000
  run: sessions_spawned 4
> node_started a#3
  nodes.a: no completed_iters, no latest_completed_iter, started_at @18
  nodes.a.iterations[2]: started_at @18, status running, no waited_ms
  run: sessions_spawned 5
> node_started a#3
  nodes.a: started_at @19
  nodes.a.iterations[2]: started_at @19
  run: sessions_spawned 6
> node_completed a#3
  nodes.a: completed_at @20, completed_iters [3], latest_completed_iter 3, status completed
  nodes.a.iterations[2]: completed_at @20, status completed
> node_completed a#3 {"skipped": true, "source": "skip_node"}
> node_stale a#3
  (derived): stalled true
  nodes.a: no completed_iters, no latest_completed_iter, status stale
  nodes.a.iterations[2]: status stale
> node_completed a#3 {"skipped": true, "reason": "by hand"}
  no (derived)
  nodes.a: completed_at @23, completed_iters [3], latest_completed_iter 3, status completed
  nodes.a.iterations[2]: completed_at @23, status completed
> node_waiting w#2
  nodes.w: iter 2, status waiting
> node_completed w#2
  nodes.w: completed_at @25, completed_iters [2], latest_completed_iter 2, status completed
  nodes.w.iterations[0]: completed_at @25, iter 2, status completed
> node_completed ghost#1
> node_completed off#1 {"skipped": true, "source": "auto_skip_unreachable", "reason": "unreachable"}
  nodes.off: completed_at @27, completed_iters [1], iter 1, latest_completed_iter 1, pruned true, skip_reason unreachable, started_at @27, status skipped
  nodes.off.iterations[0]: completed_at @27, iter 1, started_at @27, status skipped
> node_completed off#1 {"skipped": true, "source": "auto_skip_unreachable", "reason": "unreachable"}
> node_completed skip {"skipped": true, "source": "skip_node", "reason": "skipped by hand"}
  nodes.skip: completed_at @29, completed_iters [1], iter 1, latest_completed_iter 1, skip_reason "skipped by hand", started_at @29, status skipped
  nodes.skip.iterations[0]: completed_at @29, iter 1, started_at @29, status skipped
> node_waiting off#1
  nodes.off: no pruned, status waiting
> node_started off#1
  nodes.off: no completed_at, no completed_iters, no latest_completed_iter, started_at @31, status running
  nodes.off.iterations[0]: started_at @31, status running
  run: sessions_spawned 7
> node_invalidated off
  (derived): invalidated ["off"]
  no nodes.off
  no nodes.off.iterations[0]
> node_invalidated off
> node_started off#1
  nodes.off: iter 1, started_at @34, status running
  nodes.off.iterations[0]: iter 1, started_at @34, status running
  run: sessions_spawned 8
> node_failed gone#1
> node_stopped gone#1
"#,
    );
}

#[test]
fn a_run_that_waits_for_its_started_nodes_past_end() {
    follow(
        r#"
> run_started {"pipeline_name": "p", "wait_for_started_nodes": true,
>   "node_defs": [{"id": "end", "node_type": "end", "inputs": [], "outputs": []}, {"id": "a", "node_type": "agent", "inputs": [], "outputs": []},
>     {"id": "side", "node_type": "agent", "on_demand": true, "inputs": [], "outputs": []}],
>   "edges": [{"source_node": "a", "source_port": "out", "target_node": "end", "target_port": "result"},
>     {"source_node": "side", "source_port": "out", "target_node": "end", "target_port": "result"}]}
  edges[0]: source_node a, source_port out, target_node end, target_port result
  edges[1]: source_node side, source_port out, target_node end, target_port result
  end_node: id end
  node_defs[0]: id end, node_type end
  node_defs[1]: id a, node_type agent
  node_defs[2]: id side, node_type agent, on_demand true
  run: pipeline_name p, run_id run-1, sandbox off, started_at @0, status running, wait_for_started_nodes true
  start_node: input_path "_input/output.md", started_at @0, target_node_ids ["a","side"]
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
> collection_empty {"region_id": "none"}
  collection_states.none: done true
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
> command_issued {"command": "set_region_max_iter", "region_id": "late", "max_iter": 7}
  region_max_iter_overrides: late 7
> command_issued {"command": "set_region_max_iter", "region_id": "late", "max_iter": 0}
> command_issued {"command": "set_region_max_iter", "region_id": "late", "max_iter": 9}
  region_max_iter_overrides: late 9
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
    // A cap that is lifted reads as null, which the journal leaves out.
    let lifted = r#"
> run_started {"pipeline_name": "p"}
> command_issued {"command": "set_region_max_cost", "region_id": "r", "max_cost_usd": null}
"#;
    assert_eq!(run(lifted).region_max_cost_overrides["r"], None);
}

#[test]
fn a_run_on_a_provided_runner() {
    // It waits its turn, then is set aside and resumed elsewhere.
    follow(
        r#"
> run_started {"pipeline_name": "p"}
  run: pipeline_name p, run_id run-1, sandbox off, started_at @0, status running
  start_node: input_path "_input/output.md", started_at @0
> run_waiting_for_runner
  run: status waiting_for_runner
> run_assigned {"runner": "8f1c", "runner_name": "Box 1", "workspace_root": "/w", "prepared_in_ms": 740, "reference": "fetched"}
  run: left_queue_at @2, runner "8f1c", runner_name "Box 1", runner_prepared_in_ms 740, runner_reference fetched, runner_workspace /w, status running
> node_started a#1
  nodes.a: iter 1, started_at @3, status running
  nodes.a.iterations[0]: iter 1, started_at @3, status running
  run: sessions_spawned 1
> node_awaiting_user a#1 {"cause": "declared", "message": "Which?"}
  (derived): declared_wait true
  nodes.a: status awaiting_user
  nodes.a.awaiting: cause declared, message "Which?", since @4
  nodes.a.iterations[0]: open_wait_since @4, status awaiting_user
  run: awaiting_reason "Which?", status awaiting_user
> node_started b#1
  nodes.b: iter 1, started_at @5, status running
  nodes.b.iterations[0]: iter 1, started_at @5, status running
  run: sessions_spawned 2
> node_started c#2
  nodes.c: iter 2, started_at @6, status running
  nodes.c.iterations[0]: iter 2, started_at @6, status running
  run: sessions_spawned 3
> run_resume_asked
> run_set_aside {"runner": "8f1c", "runner_name": "Box 1", "nodes": [{"node_id": "a"}, {"node_id": "b", "iter": 1, "cut": true},
>   {"node_id": "c", "iter": 1, "cut": true}, {"node_id": "gone", "iter": 1}, {"iter": 1}]}
  nodes.a: set_aside true
  nodes.b: set_aside true
  run: no runner, no runner_name, no runner_workspace
  set_aside: cut ["b"], phase set_aside, runner "8f1c", runner_name "Box 1", since @8
> run_resume_asked {"answer": {"node_id": "a", "iter": 1, "text": "this one"}}
  set_aside: resume_asked_at @9
  set_aside.answers[0]: iter 1, node_id a, text "this one"
> run_resume_asked {"answer": {"node_id": "a", "iter": 1, "text": "no, that one"}}
  set_aside.answers[0]: text "no, that one"
> run_resume_waits {"reason": "all busy"}
  set_aside: phase waiting, waits_because "all busy"
> run_resuming {"runner": "9e2d"}
  set_aside: phase resuming, resuming_on "9e2d", no waits_because
> run_resume_refused {"reason": "no room"}
  set_aside: phase set_aside, refusal "no room", no resume_asked_at, no resuming_on
> run_resume_asked
  set_aside: no refusal, resume_asked_at @14
> run_resuming {"runner": "9e2d", "runner_name": "Box 2"}
  set_aside: phase resuming, resuming_on "Box 2"
> node_awaiting_user a#1 {"cause": "declared", "message": "Which?"}
  nodes.a.awaiting: since @16
> node_resumed a#1
  no (derived)
  nodes.a: no set_aside, status running
  no nodes.a.awaiting
  nodes.a.iterations[0]: no open_wait_since, status running, waited_ms 780000
  run: no awaiting_reason, status running
> run_resume_done {"runner": "9e2d", "runner_name": "Box 2", "took_ms": 1200, "nodes": ["a"]}
  last_resume: at @18, from_name "Box 1", nodes ["a"], runner_name "Box 2", took_ms 1200
  nodes.b: no set_aside
  no set_aside
  no set_aside.answers[0]
> run_resume_done
> run_set_aside {"runner": "9e2d", "nodes": [{"node_id": "b", "iter": 1, "cut": true}, {"node_id": "c", "iter": 2}]}
  nodes.b: set_aside true
  set_aside: cut ["b"], phase set_aside, runner "9e2d", since @20
> run_resume_done {"runner": "8f1c"}
  last_resume: at @21, from_name "9e2d", no nodes, runner_name "8f1c", no took_ms
  nodes.b: no set_aside
  no set_aside
> run_set_aside {"nodes": [{"node_id": "b", "iter": 1, "cut": true}]}
  nodes.b: set_aside true
  set_aside: cut ["b"], phase set_aside, since @22
> run_failed {"reason": "stop"}
  nodes.b: no set_aside
  run: completed_at @23, failure_reason stop, status failed
  no set_aside
> run_set_aside {"runner": "8f1c"}
> run_assigned {"runner": "late"}
"#,
    );
    // It is prepared there first; the preparation gives its place to the failure.
    follow(
        r#"
> run_started {"pipeline_name": "p"}
  run: pipeline_name p, run_id run-1, sandbox off, started_at @0, status running
  start_node: input_path "_input/output.md", started_at @0
> run_preparing
> run_preparing {"runner": "8f1c", "runner_name": " ", "phase": "unheard_of"}
  preparation: phase cloning, runner "8f1c", runner_name "8f1c"
  run: status preparing
> run_preparing {"runner": "8f1c", "runner_name": "Box 1", "phase": "provisioning"}
  preparation: phase provisioning, runner_name "Box 1"
> run_failed {"reason": "The Run is refused: no token. Add one.", "cause": "no token", "remedy": "Add one.", "code": "refused"}
  no preparation
  preparation_failure: cause "no token", code refused, phase provisioning, remedy "Add one.", runner "8f1c", runner_name "Box 1"
  run: completed_at @4, failure_reason "The Run is refused: no token. Add one.", status failed
"#,
    );
    follow(
        r#"
> run_started {"pipeline_name": "p"}
  run: pipeline_name p, run_id run-1, sandbox off, started_at @0, status running
  start_node: input_path "_input/output.md", started_at @0
> run_preparing {"runner": "8f1c"}
  preparation: phase cloning, runner "8f1c", runner_name "8f1c"
  run: status preparing
> run_assigned {"runner": "8f1c"}
  no preparation
  run: runner "8f1c", status running
> run_preparing {"runner": "8f1c"}
> run_failed {"reason": "gone"}
  run: completed_at @4, failure_reason gone, status failed
"#,
    );
}

/// The keys the wire always holds, and what a Run without options leaves out.
#[test]
fn a_bare_run_on_the_wire() {
    let bare = run(r#"> run_started {"pipeline_name": "p"}"#);
    assert_eq!(
        serde_json::to_value(&bare).unwrap(),
        json!({
          "collection_states": {},
          "completed_at": null,
          "edges": [],
          "foreach_states": {},
          "input": null,
          "loop_states": {},
          "node_defs": [],
          "nodes": {},
          "pipeline_name": "p",
          "run_id": "run-1",
          "sandbox": "off",
          "sessions_spawned": 0,
          "start_node": {
            "input_files": [],
            "input_images": [],
            "input_path": "_input/output.md",
            "started_at": "2026-01-01T00:00:00.000Z",
            "target_node_ids": []
          },
          "started_at": "2026-01-01T00:00:00.000Z",
          "status": "running",
          "switch_states": {}
        })
    );
    let node = run("> run_started\n> node_started a#1");
    assert_eq!(
        serde_json::to_value(&node.nodes).unwrap(),
        json!({
          "a": {
            "completed_at": null,
            "failure_reason": null,
            "frontmatter_retries": 0,
            "iter": 1,
            "iterations": [
              {
                "completed_at": null,
                "iter": 1,
                "started_at": "2026-01-01T00:01:00.000Z",
                "status": "running"
              }
            ],
            "node_id": "a",
            "started_at": "2026-01-01T00:01:00.000Z",
            "status": "running"
          }
        })
    );
}

/// What a `run_started` written by an older daemon, or damaged, projects.
#[test]
fn a_launch_payload_that_does_not_read() {
    let rows = [
        // Renamed since, without an alias: the Run goes to the host.
        r#"{"sandbox": "copy"}"#,
        r#"{"sandbox": " pure "}"#,
        r#"{"sandbox": 3}"#,
        r#"{"sandbox": "full"}"#,
        r#"{"sandbox_entries": []}"#,
        r#"{"sandbox_entries": "all"}"#,
        r#"{"sandbox_env": {}}"#,
        r#"{"sandbox_env": {"A": 1}}"#,
        r#"{"sandbox_image": {"kind": "gone"}}"#,
        r#"{"name": "", "harness": "", "agent_choice": 1, "skills": 1, "edges": 1, "node_defs": 1, "target_repos": 1}"#,
        r#"{"node_defs": [], "provisioning_rules": 1, "pipeline_version": 1, "created_by": 1, "provenance": 1}"#,
        r#"{"no_repo": true}"#,
        r#"{"source_fetch_error": {"kind": "auth", "message": " "}}"#,
        r#"{"source_fetch_error": {"message": "timed out"}}"#,
        r#"{"image_source": "registry", "dockerfile": "x"}"#,
    ];
    let bare = serde_json::to_value(run("> run_started {}")).unwrap();
    let seen = rows.map(|payload| {
        let run = run(&format!("> run_started {payload}"));
        let wire = serde_json::to_value(&run).unwrap();
        let mut wire = wire.as_object().unwrap().clone();
        wire.retain(|key, value| bare.get(key) != Some(value));
        for (key, raw) in [
            ("raw entries", &run.sandbox_raw_errors.entries),
            ("raw env", &run.sandbox_raw_errors.env),
            ("raw image", &run.sandbox_raw_errors.image),
        ] {
            raw.as_ref().map(|raw| wire.insert(key.into(), json!(raw)));
        }
        format!("{payload} -> {}", json!(wire))
    });
    assert_eq!(seen, ["{\"sandbox\": \"copy\"} -> {}", "{\"sandbox\": \" pure \"} -> {}", "{\"sandbox\": 3} -> {}", "{\"sandbox\": \"full\"} -> {\"sandbox\":\"full\"}", "{\"sandbox_entries\": []} -> {\"sandbox_entries\":[]}", "{\"sandbox_entries\": \"all\"} -> {\"raw entries\":\"\\\"all\\\"\"}", "{\"sandbox_env\": {}} -> {\"sandbox_env\":{}}", "{\"sandbox_env\": {\"A\": 1}} -> {\"raw env\":\"{\\\"A\\\":1}\"}", "{\"sandbox_image\": {\"kind\": \"gone\"}} -> {\"raw image\":\"{\\\"kind\\\":\\\"gone\\\"}\"}", "{\"name\": \"\", \"harness\": \"\", \"agent_choice\": 1, \"skills\": 1, \"edges\": 1, \"node_defs\": 1, \"target_repos\": 1} -> {}", "{\"node_defs\": [], \"provisioning_rules\": 1, \"pipeline_version\": 1, \"created_by\": 1, \"provenance\": 1} -> {}", "{\"no_repo\": true} -> {\"no_repo\":true}", "{\"source_fetch_error\": {\"kind\": \"auth\", \"message\": \" \"}} -> {}", "{\"source_fetch_error\": {\"message\": \"timed out\"}} -> {\"source_fetch_error\":{\"kind\":\"failed\",\"message\":\"timed out\"}}", "{\"image_source\": \"registry\", \"dockerfile\": \"x\"} -> {}"]);
}

/// The nodes `Start` reaches: along its edges, else those no unconditional edge enters.
#[test]
fn the_entry_nodes_of_a_run() {
    let targets = |start: bool, edges: &[(&str, &str, bool)]| {
        let node = |id: &str, kind: &str| json!({ "id": id, "node_type": kind, "inputs": [], "outputs": [] });
        let mut defs = vec![node("a", "agent"), node("b", "agent"), node("c", "agent")];
        if start {
            defs.push(node("start", "start"));
        }
        let edges = edges.iter().map(|(from, to, when)| {
            let mut edge = json!({ "source_node": from, "source_port": "out",
                                   "target_node": to, "target_port": "in" });
            if *when {
                edge["when_clause"] =
                    json!({ "port": "out", "field": "x", "op": "eq", "value": 1 });
            }
            edge
        });
        let edges: Vec<_> = edges.collect();
        let run = run(&format!(
            "> run_started {}",
            json!({ "node_defs": defs, "edges": edges })
        ));
        run.start_node.unwrap().target_node_ids.join(" ")
    };
    let seen = [
        targets(true, &[("start", "a", false), ("a", "b", false)]),
        targets(true, &[("start", "a", false), ("start", "c", true)]),
        targets(true, &[("a", "b", false)]),
        targets(false, &[("a", "b", false), ("b", "c", false)]),
        targets(false, &[("a", "b", false), ("b", "a", true)]),
        targets(false, &[]),
    ];
    assert_eq!(seen, ["a", "a c", "", "a", "a c", "a b c"]);
}

/// A table of `rows` by `columns`, each cell what `cell` says.
fn table(
    rows: &[(&str, &str)],
    columns: &[(&str, &str)],
    cell: impl Fn(&str, &str) -> String,
) -> String {
    let mut lines = vec![columns
        .iter()
        .fold(format!("{:<20}", ""), |line, (name, _)| {
            format!("{line} {name:<14}")
        })];
    lines.extend(rows.iter().map(|(name, before)| {
        columns
            .iter()
            .fold(format!("{name:<20}"), |line, (_, event)| {
                format!("{line} {:<14}", cell(before, event))
            })
    }));
    let lines: Vec<_> = lines.iter().map(|line| line.trim_end()).collect();
    lines.join("\n")
}

fn word(status: impl serde::Serialize) -> String {
    json!(status).as_str().unwrap().to_string()
}

#[test]
fn what_each_event_does_to_a_run_in_each_status() {
    let rows = [
        ("running", ""),
        ("awaiting_user", "> run_interrupted {\"reason\": \"x\"}"),
        ("completed", "> run_completed"),
        ("failed", "> run_failed"),
        ("skipped", "> run_skipped"),
        ("halted", "> run_halted"),
        ("paused", "> run_paused"),
        ("archived", "> run_archived"),
        ("waiting_for_runner", "> run_waiting_for_runner"),
        ("preparing", "> run_preparing {\"runner\": \"r\"}"),
    ];
    let columns = [
        ("paused", "> run_paused"),
        ("resumed", "> run_resumed"),
        ("interrupted", "> run_interrupted"),
        ("waiting", "> run_waiting_for_runner"),
        ("preparing", "> run_preparing {\"runner\": \"r\"}"),
        ("assigned", "> run_assigned {\"runner\": \"r\"}"),
        (
            "reopen_run",
            "> command_issued {\"command\": \"reopen_run\"}",
        ),
        ("modified", "> pipeline_modified"),
        ("conflict", "> merge_conflict_detected a#1"),
    ];
    let seen = table(&rows, &columns, |before, event| {
        word(run(&format!("> run_started\n{before}\n{event}")).status)
    });
    assert_str_eq!(
        seen,
        r#"                     paused         resumed        interrupted    waiting        preparing      assigned       reopen_run     modified       conflict
running              paused         running        awaiting_user  waiting_for_runner preparing      running        running        running        running
awaiting_user        paused         awaiting_user  awaiting_user  awaiting_user  awaiting_user  awaiting_user  running        awaiting_user  awaiting_user
completed            completed      completed      completed      completed      completed      completed      running        completed      completed
failed               failed         failed         failed         failed         failed         failed         running        failed         failed
skipped              skipped        skipped        skipped        skipped        skipped        skipped        running        skipped        skipped
halted               halted         halted         halted         halted         halted         halted         running        halted         halted
paused               paused         running        awaiting_user  paused         paused         paused         paused         paused         paused
archived             archived       archived       archived       archived       archived       archived       archived       archived       archived
waiting_for_runner   waiting_for_runner waiting_for_runner awaiting_user  waiting_for_runner waiting_for_runner running        waiting_for_runner waiting_for_runner waiting_for_runner
preparing            preparing      preparing      awaiting_user  preparing      preparing      running        preparing      preparing      preparing"#
    );
    let live = rows.map(|(name, before)| {
        let status = run(&format!("> run_started\n{before}")).status;
        assert_eq!(word(&status), name);
        (
            name,
            status.is_live(),
            status.is_terminal(),
            status.before_first_node(),
        )
    });
    assert_eq!(
        live,
        [
            ("running", true, false, false),
            ("awaiting_user", true, false, false),
            ("completed", false, true, false),
            ("failed", false, true, false),
            ("skipped", false, true, false),
            ("halted", false, true, false),
            ("paused", true, false, false),
            ("archived", false, true, false),
            ("waiting_for_runner", true, false, true),
            ("preparing", true, false, true)
        ]
    );
}

#[test]
fn what_each_event_does_to_a_node_in_each_status() {
    let started = "> node_started a#2";
    let rows = [
        ("(absent)", String::new()),
        ("waiting", "> node_waiting a#2".to_string()),
        ("running", started.to_string()),
        (
            "awaiting_user",
            format!("{started}\n> node_awaiting_user a#2"),
        ),
        ("completed", format!("{started}\n> node_completed a#2")),
        (
            "skipped",
            "> node_completed a#2 {\"skipped\": true}".to_string(),
        ),
        ("failed", format!("{started}\n> node_failed a#2")),
        ("stopped", format!("{started}\n> node_stopped a#2")),
        ("stale", format!("{started}\n> node_stale a#2")),
        ("interrupted", format!("{started}\n> node_interrupted a#2")),
    ];
    let columns = [
        ("waiting", "> node_waiting a#2"),
        ("started", "> node_started a#2"),
        ("released", "> node_completion_released a#2"),
        ("resumed", "> node_resumed a#2"),
        ("awaiting", "> node_awaiting_user a#2"),
        ("completed", "> node_completed a#2"),
        ("skipped", "> node_completed a#2 {\"skipped\": true}"),
        ("failed", "> node_failed a#2"),
        ("failed #1", "> node_failed a#1"),
        ("interrupted", "> node_interrupted a#2"),
        ("stopped", "> node_stopped a#2"),
        ("stale", "> node_stale a#2"),
        ("run_resumed", "> run_resumed"),
        (
            "reopen_run",
            "> command_issued {\"command\": \"reopen_run\"}",
        ),
    ];
    let node = |journal: &str| run(journal).nodes.remove("a");
    let rows = rows
        .each_ref()
        .map(|(name, before)| (*name, before.as_str()));
    let seen = table(&rows, &columns, |before, event| {
        node(&format!("> run_started\n{before}\n{event}")).map_or("-".into(), |a| word(a.status))
    });
    assert_str_eq!(
        seen,
        r#"                     waiting        started        released       resumed        awaiting       completed      skipped        failed         failed #1      interrupted    stopped        stale          run_resumed    reopen_run
(absent)             waiting        running        -              -              -              -              skipped        -              -              interrupted    -              -              -              -
waiting              waiting        running        running        waiting        awaiting_user  completed      completed      failed         waiting        interrupted    stopped        stale          waiting        waiting
running              waiting        running        running        running        awaiting_user  completed      completed      failed         running        interrupted    stopped        stale          running        running
awaiting_user        waiting        running        running        running        awaiting_user  completed      completed      failed         awaiting_user  interrupted    stopped        stale          awaiting_user  awaiting_user
completed            waiting        running        running        completed      awaiting_user  completed      completed      failed         completed      interrupted    stopped        stale          completed      completed
skipped              waiting        running        running        skipped        awaiting_user  completed      skipped        failed         skipped        interrupted    stopped        stale          skipped        skipped
failed               waiting        running        running        failed         awaiting_user  completed      completed      failed         failed         interrupted    stopped        stale          failed         failed
stopped              waiting        running        running        stopped        awaiting_user  completed      completed      failed         stopped        interrupted    stopped        stale          stopped        stopped
stale                waiting        running        running        stale          awaiting_user  completed      completed      failed         stale          interrupted    stopped        stale          stale          stale
interrupted          waiting        running        running        interrupted    awaiting_user  completed      completed      failed         interrupted    interrupted    stopped        stale          interrupted    interrupted"#
    );
    let says = rows.map(|(name, before)| {
        let Some(NodeState { status, .. }) = node(&format!("> run_started\n{before}")) else {
            return (name, [false; 4]);
        };
        assert_eq!(word(&status), name);
        (
            name,
            [
                status.holds_session(),
                status.can_progress(),
                status.is_interrupted(),
                status.is_settled_complete(),
            ],
        )
    });
    assert_eq!(
        says,
        [
            ("(absent)", [false, false, false, false]),
            ("waiting", [false, true, false, false]),
            ("running", [true, true, false, false]),
            ("awaiting_user", [true, true, false, false]),
            ("completed", [false, false, false, true]),
            ("skipped", [false, false, false, true]),
            ("failed", [false, false, false, false]),
            ("stopped", [false, false, false, false]),
            ("stale", [false, false, false, false]),
            ("interrupted", [false, false, true, false])
        ]
    );
}

/// A Run is stalled when it runs, a node went stale and no node is active.
#[test]
fn a_stalled_run() {
    let start = "> run_started\n> node_started a#1\n";
    let rows = [
        ("no stale node", "> node_completed a#1"),
        ("stale", "> node_stale a#1"),
        ("another runs", "> node_stale a#1\n> node_started b#1"),
        ("another waits", "> node_stale a#1\n> node_waiting b#1"),
        (
            "another is done",
            "> node_started b#1\n> node_completed b#1\n> node_stale a#1",
        ),
        ("back", "> node_stale a#1\n> node_started a#1"),
        ("paused", "> node_stale a#1\n> run_paused"),
        ("completed", "> node_stale a#1\n> run_completed"),
        (
            "old resolver",
            "> node_stale a#1\n> merge_resolver_started a#1",
        ),
    ];
    let seen = rows.map(|(name, events)| (name, is_stalled(&run(&format!("{start}{events}")))));
    let stalled = ["stale", "another is done", "old resolver"];
    assert_eq!(seen, rows.map(|(name, _)| (name, stalled.contains(&name))));
}

#[test]
fn whether_every_node_of_a_list_is_completed() {
    let run = run("> run_started\n> node_started a#1\n> node_completed a#1\n> node_started b#1\n> node_failed b#1\n\
                   > node_completed off#1 {\"skipped\": true}");
    let rows: [(&[&str], bool); 6] = [
        (&["a"], true),
        (&["a", "off"], true),
        (&[], false),
        (&["a", "b"], false),
        (&["b"], false),
        (&["a", "missing"], false),
    ];
    let seen = rows.map(|(ids, _)| {
        (
            ids,
            run.all_nodes_completed(&ids.iter().map(|id| id.to_string()).collect::<Vec<_>>()),
        )
    });
    assert_eq!(seen, rows);
    assert_eq!(run.node_status("b"), Some(&NodeStatus::Failed));
    assert_eq!(run.node_status("missing"), None);
    assert_eq!(
        (
            run.latest_completed_iter("missing"),
            run.completed_iters("missing")
        ),
        (None, vec![])
    );
}

/// The operator's gestures on regions and cycles, summed over the whole journal.
#[test]
fn the_laps_an_operator_grants() {
    let events = events(
        r#"
> run_started {"command": "bump_region", "region_id": "r", "additional_iter": 9, "node_id": "a"}
> command_issued {"command": "bump_region", "region_id": "r", "additional_iter": 2}
> command_issued {"command": "bump_region", "region_id": "r", "additional_iter": 3}
> command_issued {"command": "bump_region", "region_id": "s"}
> command_issued {"command": "end_region", "region_id": "s"}
> command_issued {"command": "end_region"}
> command_issued {"command": "extend_cycle", "node_id": "a", "additional_iter": 2}
> command_issued {"command": "extend_cycle", "node_id": "a", "additional_iter": 3}
> command_issued {"command": "extend_cycle", "node_id": "b"}
> command_issued
"#,
    );
    let mut routes: Vec<_> = collect_region_routes(&events).into_iter().collect();
    routes.sort_by(|a, b| a.0.cmp(&b.0));
    let route = |bumped_by, ended| RegionRoute { bumped_by, ended };
    assert_eq!(
        routes,
        [("r".into(), route(5, false)), ("s".into(), route(0, true))]
    );
    let extensions: Vec<_> = collect_cycle_extensions(&events).into_iter().collect();
    assert_eq!(extensions, [("a".to_string(), 5)]);
}

#[test]
fn the_code_at_the_head_of_a_reason() {
    let rows = [
        ("session_died: its session is gone", Some("session_died")),
        ("code_2: x", Some("code_2")),
        ("Session died: gone", None),
        ("two words: gone", None),
        (": gone", None),
        ("session_died:  ", None),
        ("session_died", None),
    ];
    assert_eq!(
        rows.map(|(reason, _)| (reason, parse_reason_code(reason))),
        rows.map(|(reason, code)| (reason, code.map(String::from)))
    );
    assert_eq!(
        interrupt_payload("a_code", "why"),
        json!({ "reason_code": "a_code", "reason": "why" })
    );
}

/// `project` runs on every append: whatever the journal holds, it answers.
#[test]
fn a_journal_that_makes_no_run() {
    assert!(project(&[]).is_none());
    for fragment in [
        "> command_issued {\"command\": \"stop_node\"}",
        "> node_started a#1",
        "> run_completed",
    ] {
        assert!(project(&events(fragment)).is_none(), "{fragment}");
    }
    let started: Event = events("> node_started a#1").remove(0);
    let mut state = RunState::new("run-1".into(), String::new());
    apply_run_event(&mut state, &started);
    assert!(
        state.nodes.is_empty(),
        "{:?} belongs to another applier",
        EventKind::NodeStarted
    );
}
