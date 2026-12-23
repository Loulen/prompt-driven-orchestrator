//! What a Run keeps of its launch, whoever wrote it.

use pretty_assertions::assert_eq;

use super::*;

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
    // The reason is the cause when nothing names one; a Run that is stopped keeps no failure.
    follow(
        r#"
> run_started {"pipeline_name": "p"}
  run: pipeline_name p, run_id run-1, sandbox off, started_at @0, status running
  start_node: input_path "_input/output.md", started_at @0
> run_preparing {"runner": "8f1c"}
  preparation: phase cloning, runner "8f1c", runner_name "8f1c"
  run: status preparing
> run_failed {"reason": "gone"}
  no preparation
  preparation_failure: cause gone, phase cloning, runner "8f1c", runner_name "8f1c"
  run: completed_at @2, failure_reason gone, status failed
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
> run_halted
  no preparation
  run: completed_at @2, status halted
"#,
    );
    // Placed at once, it left no queue.
    follow(
        r#"
> run_started {"pipeline_name": "p"}
  run: pipeline_name p, run_id run-1, sandbox off, started_at @0, status running
  start_node: input_path "_input/output.md", started_at @0
> run_assigned {"runner": "8f1c"}
  run: runner "8f1c"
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
    // A graph, a loop, collections and a second repository, all with nothing to say yet.
    let graph = run(r#"
> run_started {"target_repos": [{"repo": "/src/lib", "alias": "lib", "sha": "d1", "read_only": false}],
>   "node_defs": [{"id": "a", "node_type": "agent", "isolated_worktree": false, "inputs": [], "outputs": []},
>     {"id": "end", "node_type": "end", "inputs": [{"name": "result"}], "outputs": []}]}
> loop_iter_started {"loop_node_id": "fix", "iter": 1, "max_iter": 2}
> collection_started {"region_id": "fan", "entry": "a", "members": ["a"], "total_items": 1}
> for_each_started {"foreach_node_id": "each", "total_items": 2}
"#);
    let wire = serde_json::to_value(&graph).unwrap();
    let held = [
        "collection_states",
        "end_node",
        "foreach_states",
        "loop_states",
        "node_defs",
        "target_repos",
    ];
    let held = held.map(|key| (key.to_string(), wire[key].clone()));
    let held: serde_json::Map<_, _> = held.into_iter().collect();
    assert_eq!(
        serde_json::Value::from(held),
        json!({
          "collection_states": { "fan": { "done": false, "entry": "a", "members": ["a"], "region_id": "fan", "total_items": 1 } },
          "end_node": { "id": "end", "ports": [{ "fired_at": null, "port_name": "result", "reason": null, "status": "pending" }] },
          "foreach_states": { "each": { "break_received": false, "done": false, "foreach_node_id": "each", "total_items": 2 } },
          "loop_states": { "fix": { "break_received": false, "current_iter": 1, "done": false, "loop_node_id": "fix", "max_iter": 2 } },
          "node_defs": [
            { "id": "a", "inputs": [], "isolated_worktree": false, "node_type": "agent", "outputs": [], "view_x": null, "view_y": null },
            { "id": "end", "inputs": [{ "name": "result" }], "node_type": "end", "outputs": [], "view_x": null, "view_y": null }
          ],
          "target_repos": [{ "alias": "lib", "repo": "/src/lib", "sha": "d1" }]
        })
    );
    // A lap written before the waits were counted.
    let old = json!({ "iter": 1, "status": "running", "started_at": null, "completed_at": null });
    let old: IterationInfo = serde_json::from_value(old).unwrap();
    assert_eq!(old.waited_ms, 0);
    // A Run on the host waits for no container, whatever its journal says.
    let host = run("> run_started\n> sandbox_prep_started");
    assert_eq!(host.sandbox_spawn_block(), None);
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
        r#"{"sandbox_image": {"kind": "registry", "path": "/x"}}"#,
        r#"{"sandbox_image": {"kind": "dockerfile", "path": "/x"}}"#,
        r#"{"name": "", "harness": "", "agent_choice": 1, "skills": 1, "edges": 1, "node_defs": 1, "target_repos": 1}"#,
        r#"{"node_defs": [], "provisioning_rules": 1, "pipeline_version": 1, "created_by": 1, "provenance": 1}"#,
        r#"{"no_repo": true}"#,
        r#"{"source_fetch_error": {"kind": "auth", "message": " "}}"#,
        r#"{"source_fetch_error": {"message": "timed out"}}"#,
        // A kind this version does not know.
        r#"{"source_fetch_error": {"kind": "proxy_refused", "message": "407"}}"#,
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
    assert_eq!(seen, ["{\"sandbox\": \"copy\"} -> {}", "{\"sandbox\": \" pure \"} -> {}", "{\"sandbox\": 3} -> {}", "{\"sandbox\": \"full\"} -> {\"sandbox\":\"full\"}", "{\"sandbox_entries\": []} -> {\"sandbox_entries\":[]}", "{\"sandbox_entries\": \"all\"} -> {\"raw entries\":\"\\\"all\\\"\"}", "{\"sandbox_env\": {}} -> {\"sandbox_env\":{}}", "{\"sandbox_env\": {\"A\": 1}} -> {\"raw env\":\"{\\\"A\\\":1}\"}", "{\"sandbox_image\": {\"kind\": \"gone\"}} -> {\"raw image\":\"{\\\"kind\\\":\\\"gone\\\"}\"}", "{\"sandbox_image\": {\"kind\": \"registry\", \"path\": \"/x\"}} -> {\"raw image\":\"{\\\"kind\\\":\\\"registry\\\",\\\"path\\\":\\\"/x\\\"}\"}", "{\"sandbox_image\": {\"kind\": \"dockerfile\", \"path\": \"/x\"}} -> {\"sandbox_image\":{\"kind\":\"dockerfile\",\"path\":\"/x\"}}", "{\"name\": \"\", \"harness\": \"\", \"agent_choice\": 1, \"skills\": 1, \"edges\": 1, \"node_defs\": 1, \"target_repos\": 1} -> {}", "{\"node_defs\": [], \"provisioning_rules\": 1, \"pipeline_version\": 1, \"created_by\": 1, \"provenance\": 1} -> {}", "{\"no_repo\": true} -> {\"no_repo\":true}", "{\"source_fetch_error\": {\"kind\": \"auth\", \"message\": \" \"}} -> {}", "{\"source_fetch_error\": {\"message\": \"timed out\"}} -> {\"source_fetch_error\":{\"kind\":\"failed\",\"message\":\"timed out\"}}", "{\"source_fetch_error\": {\"kind\": \"proxy_refused\", \"message\": \"407\"}} -> {\"source_fetch_error\":{\"kind\":\"proxy_refused\",\"message\":\"407\"}}", "{\"image_source\": \"registry\", \"dockerfile\": \"x\"} -> {}"]);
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
