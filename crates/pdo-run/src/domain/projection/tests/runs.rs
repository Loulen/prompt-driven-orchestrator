//! Whole Runs, from their launch to their end.

use super::*;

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
> merge_conflict_detected plan#1 {"reason": "conflict merging plan", "detail": "CONFLICT in shared.txt"}
> merge_resolved_in_node_favour plan#1
> run_renamed {"name": ""}
  run: no name
> run_renamed {"name": "Fix the login"}
  run: name "Fix the login"
> run_repos_edited {"target_repos": [{"repo": "/src/new", "alias": "new", "sha": "0a1b2c"}, {"repo": "/src/lib", "alias": "lib", "sha": "def456", "read_only": true}]}
  target_repos[0]: alias new, no base_branch, no read_only, repo /src/new, sha "0a1b2c"
  target_repos[1]: alias lib, read_only true, repo /src/lib, sha def456
> run_repos_edited {"target_repos": []}
  no target_repos[0]
  no target_repos[1]
> node_started build#1
  nodes.build: iter 1, started_at @23, status running
  nodes.build.iterations[0]: iter 1, started_at @23, status running
  run: sessions_spawned 2
> node_auto_completed plan#1
  nodes.plan: completed_at @24, completed_iters [1], latest_completed_iter 1, status completed
  nodes.plan.iterations[0]: completed_at @24, status completed
  run: waiting_for_started_nodes 1
> node_completed build#1
  nodes.build: completed_at @25, completed_iters [1], latest_completed_iter 1, status completed
  nodes.build.iterations[0]: completed_at @25, status completed
  run: no waiting_for_started_nodes
> run_completed
  end_node.ports[0]: fired_at @26, status received
  end_node.ports[1]: fired_at @26, status received
  run: completed_at @26, status completed
> pipeline_modified
> pipeline_lint
> manager_started
> manager_stopped
> run_repos_edited {"target_repos": [{"repo": "/src/late", "alias": "late", "sha": "0a1b2c"}]}
> review_comment_sent {"id": "rc1", "path": "a.rs", "side": "new", "line": 3, "from_ref": "fork", "to_ref": "tip", "text": "why?",
>   "excerpt": "x", "author": "user", "sent_at": "now", "batch_id": "b1"}
  review_comments[0]: author user, batch_id b1, excerpt x, from_ref fork, id rc1, line 3, path a.rs, sent_at now, side new, status sent, text "why?", to_ref tip
> review_comment_replied {"id": "rc1", "author": "manager", "text": "fixed"}
  review_comments[0].replies[0]: at @33, author manager, text fixed
> review_comment_resolved {"id": "rc1"}
  review_comments[0]: resolved_at @34, resolved_by user, status resolved
> review_comment_reopened {"id": "rc1"}
  review_comments[0]: reopened_at @35, reopened_by user, no resolved_at, no resolved_by, status sent
> run_archive_incomplete {"cause": "busy", "left_on_disk": ["/runs/run-1"], "bytes_left": 12}
  archive_incomplete: at @36, bytes_left 12, cause busy, left_on_disk ["/runs/run-1"]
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
> node_started b#2
  nodes.b: no failure_reason, iter 2, no missing_outputs, started_at @12, status running
  no nodes.b.frontmatter_violations[0]
  nodes.b.iterations[1]: iter 2, started_at @12, status running
  run: awaiting_reason "no code here", no awaiting_reason_code, sessions_spawned 5
> node_stopped b#2 {"reason": "killed"}
  nodes.b: completed_at @13, failure_reason killed, status stopped
  nodes.b.iterations[1]: completed_at @13, status stopped
> node_started s#1
  nodes.s: iter 1, started_at @14, status running
  nodes.s.iterations[0]: iter 1, started_at @14, status running
  run: sessions_spawned 6
> node_stopped s#1
  nodes.s: completed_at @15, status stopped
  nodes.s.iterations[0]: completed_at @15, status stopped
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
> run_interrupted {"reason": " still nothing ", "reason_code": "run_stalled", "region_id": "fan"}
  run: awaiting_reason "still nothing", awaiting_reason_code run_stalled, awaiting_region_id fan, status awaiting_user
> run_paused
  run: status paused
> run_resumed
  run: no awaiting_reason, no awaiting_reason_code, no awaiting_region_id, status running
> node_started c {"harness": "claude", "model": "opus"}
  nodes.c: harness claude, iter 1, started_at @22, status running
  nodes.c.iterations[0]: iter 1, started_at @22, status running
  run: sessions_spawned 7
> node_stale c
  (derived): stalled true
  nodes.c: status stale
  nodes.c.iterations[0]: status stale
> run_failed {"reason": " budget "}
  (derived): no stalled
  run: completed_at @24, failure_reason budget, status failed
> command_issued {"command": "reopen_run"}
  (derived): stalled true
  run: no completed_at, no failure_reason, status running
> run_failed {"reason": "  "}
  (derived): no stalled
  run: completed_at @26, status failed
> command_issued {"command": "reopen_run"}
  (derived): stalled true
  run: no completed_at, status running
> run_skipped {"reason": "nothing to do"}
  (derived): no stalled
  run: completed_at @28, failure_reason "nothing to do", status skipped
> command_issued {"command": "reopen_run"}
  (derived): stalled true
  run: no completed_at, no failure_reason, status running
> run_halted {"reason": "stop", "message": "stopped by hand"}
  (derived): no stalled
  end_node.ports[0]: fired_at @30, reason "stopped by hand", status received
  run: completed_at @30, failure_reason "stopped by hand", status halted
> run_interrupted {"reason": "too late"}
> run_archived
  no end_node
  no end_node.ports[0]
  run: status archived
  no start_node
> command_issued {"command": "reopen_run"}
"#,
    );
    // Archived while it ran: it ends there.
    follow(
        r#"
> run_started {"pipeline_name": "p"}
  run: pipeline_name p, run_id run-1, sandbox off, started_at @0, status running
  start_node: input_path "_input/output.md", started_at @0
> run_archived
  run: completed_at @1, status archived
  no start_node
"#,
    );
    // An old one: `merge` was a type of node, and an agent solved the conflicts.
    follow(
        r#"
> run_started {"pipeline_name": "p", "node_defs": [{"id": "gather", "name": "Gather", "node_type": "merge", "view_x": null, "view_y": null,
>   "inputs": [{"name": "branches", "side": "left"}], "outputs": [{"name": "merged", "side": "right"}]}]}
  node_defs[0]: id gather, name Gather, node_type merge
  node_defs[0].inputs[0]: name branches
  node_defs[0].outputs[0]: name merged
  run: pipeline_name p, run_id run-1, sandbox off, started_at @0, status running
  start_node: input_path "_input/output.md", started_at @0, target_node_ids ["gather"]
> node_started gather#1 {"node_type": "merge", "isolated_worktree": true}
  nodes.gather: isolated_worktree true, iter 1, started_at @1, status running
  nodes.gather.iterations[0]: iter 1, started_at @1, status running
  run: sessions_spawned 1
> merge_resolver_started {"conflicting_node_id": "gather", "iter": 1}
> merge_resolver_completed
"#,
    );
}
