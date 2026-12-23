//! The same table for the loops: the regions of today, then the `loop` node of the older pipelines.

use super::*;

/// While a loop goes on, its exits are neither ready nor dead. Once it is over, before its last lap or
/// after it, the ones it did not take are dead.
#[test]
fn the_exits_of_a_loop() {
    let graph = r#"
start -> build
build -> check
check -> build else
check -> ship when {"verdict": {"eq": "PASS"}}
check -> abort when {"verdict": {"eq": "REJECT"}}
ship -> end
abort -> end
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 3}
"#;
    decides(
        graph,
        r#"
> run_started
  ready: build
> node_started build#1
> node_completed build#1
  routes: start check#1
  ready: check
> node_started check#1
> node_completed check#1 {"read": {"verdict": "FAIL"}}
  routes: lap 2 of 3 in fix, start build#2
> loop_iter_started {"loop_node_id": "fix", "iter": 2, "max_iter": 3}
> node_started build#2
> node_completed build#2
  routes: start check#2
> node_started check#2
> node_completed check#2 {"read": {"verdict": "PASS"}}
  routes: start ship#1
  dead: abort
"#,
    );
    decides(
        graph,
        r#"
> run_started
  ready: build
> node_started build#1
> node_completed build#1
  routes: start check#1
  ready: check
> node_started check#1
> node_completed check#1 {"read": {"verdict": "FAIL"}}
  routes: lap 2 of 3 in fix, start build#2
> loop_iter_started {"loop_node_id": "fix", "iter": 2, "max_iter": 3}
> node_started build#2
> node_completed build#2
  routes: start check#2
> node_started check#2
> node_completed check#2 {"read": {"verdict": "FAIL"}}
  routes: lap 3 of 3 in fix, start build#3
> loop_iter_started {"loop_node_id": "fix", "iter": 3, "max_iter": 3}
> node_started build#3
> node_completed build#3
  routes: start check#3
> node_started check#3
> node_completed check#3 {"read": {"verdict": "FAIL"}}
  routes: park region_exhausted, park unrouted
  dead: ship, abort
> run_interrupted {"reason": "exhausted", "reason_code": "region_exhausted"}
  dead: ship, abort
> node_completed ship#1 {"skipped": true, "source": "auto_skip_unreachable"}
  dead: abort
"#,
    );
}

/// A loop, a collection and a branch not taken feed one node: it starts when the last of them is
/// settled, whichever it is, and not between two laps.
#[test]
fn a_loop_and_a_collection_into_one_node() {
    let graph = r#"
start -> plan
plan -> build
plan -> work
plan -> fallback when {"go": {"eq": false}}
build -> check
check -> build when {"verdict": {"eq": "FAIL"}}
check -> sum when {"verdict": {"eq": "PASS"}}
work -> sum.notes
fallback -> sum.notes
sum -> end
loop {"id": "review", "kind": "bounded", "members": ["build", "check"], "max_iter": 2}
loop {"id": "fan", "kind": "collection", "members": ["work"], "over": "items"}
"#;
    // The collection ends first, the loop fails once.
    decides(
        graph,
        r#"
> run_started
  ready: plan
> node_started plan#1
> node_completed plan#1 {"read": {"go": true, "items": ["a", "b"]}}
  routes: lap 1 of 2 in review, start build#1, 2 items in fan, start work#1, start work#2
  ready: build
  dead: fallback
> loop_iter_started {"loop_node_id": "review", "iter": 1, "max_iter": 2}
  ready: build
  dead: fallback
> collection_started {"region_id": "fan", "entry": "work", "members": ["work"], "total_items": 2}
  ready: build
  dead: fallback
> node_completed fallback#1 {"skipped": true, "source": "auto_skip_unreachable"}
  ready: build
> node_started build#1
> node_started work#1
> node_started work#2
> node_completed work#2
> node_completed work#1
  barrier: CollectionDone { region_id: "fan" }
> collection_done {"region_id": "fan"}
> node_completed build#1
  routes: start check#1
  ready: check
> node_started check#1
> node_completed check#1 {"read": {"verdict": "FAIL"}}
  routes: lap 2 of 2 in review, start build#2
> loop_iter_started {"loop_node_id": "review", "iter": 2, "max_iter": 2}
> node_started build#2
> node_completed build#2
  routes: start check#2
> node_started check#2
> node_completed check#2 {"read": {"verdict": "PASS"}}
  routes: start sum#1
  ready: sum
"#,
    );
    // The loop ends when half of the collection is done.
    decides(
        graph,
        r#"
> run_started
  ready: plan
> node_started plan#1
> node_completed plan#1 {"read": {"go": true, "items": ["a", "b"]}}
  routes: lap 1 of 2 in review, start build#1, 2 items in fan, start work#1, start work#2
  ready: build
  dead: fallback
> collection_started {"region_id": "fan", "entry": "work", "members": ["work"], "total_items": 2}
  ready: build
  dead: fallback
> node_completed fallback#1 {"skipped": true, "source": "auto_skip_unreachable"}
  ready: build
> node_started build#1
> node_started work#1
> node_started work#2
> node_completed work#1
> node_completed build#1
  routes: start check#1
  ready: check
> node_started check#1
> node_completed check#1 {"read": {"verdict": "PASS"}}
> node_completed work#2
  barrier: CollectionDone { region_id: "fan" }, start sum#1
"#,
    );
    // Its last lap leaves by an edge on `iter`.
    let last_lap = graph.replace(
        r#"check -> sum when {"verdict": {"eq": "PASS"}}"#,
        r#"check -> sum when {"iter": {"gte": 2}}"#,
    );
    decides(
        &last_lap,
        r#"
> run_started
  ready: plan
> node_started plan#1
> node_completed plan#1 {"read": {"go": true, "items": ["a"]}}
  routes: lap 1 of 2 in review, start build#1, 1 items in fan, start work#1
  ready: build
  dead: fallback
> collection_started {"region_id": "fan", "entry": "work", "members": ["work"], "total_items": 1}
  ready: build
  dead: fallback
> node_completed fallback#1 {"skipped": true, "source": "auto_skip_unreachable"}
  ready: build
> node_started work#1
  ready: build
> loop_iter_started {"loop_node_id": "review", "iter": 1, "max_iter": 2}
  ready: build
> node_started build#1
> node_completed build#1
  routes: start check#1
  ready: check
> node_started check#1
> node_completed check#1 {"read": {"verdict": "FAIL"}}
  routes: lap 2 of 2 in review, start build#2
> loop_iter_started {"loop_node_id": "review", "iter": 2, "max_iter": 2}
> node_started build#2
> node_completed build#2
  routes: start check#2
> node_started check#2
> node_completed check#2 {"read": {"verdict": "FAIL"}}
> node_completed work#1
  barrier: CollectionDone { region_id: "fan" }, start sum#1
"#,
    );
    // The loop ends first, however it does.
    let mut told = String::new();
    for (over, last) in [
        ("", r#"{"read": {"verdict": "PASS"}}"#),
        (
            "> loop_iter_started {\"loop_node_id\": \"review\", \"iter\": 2, \"max_iter\": 2}\n",
            r#"{"read": {"verdict": "FAIL"}}"#,
        ),
        (
            "> command_issued {\"command\": \"end_region\", \"region_id\": \"review\"}\n",
            r#"{"read": {"verdict": "FAIL"}}"#,
        ),
        (
            "> command_issued {\"command\": \"force_route\", \"from\": \"review\", \"target\": \"sum\"}\n",
            r#"{"read": {"verdict": "FAIL"}}"#,
        ),
        (
            "> command_issued {\"command\": \"force_route\", \"from\": \"check\", \"target\": \"sum\"}\n",
            r#"{"read": {"verdict": "FAIL"}}"#,
        ),
        ("", r#"{"read": {"verdict": "FAIL"}}"#),
    ] {
        let lap_1 = r#"> node_started build#1
> node_completed build#1
> node_started check#1
> node_completed check#1 {"read": {"verdict": "FAIL"}}
"#;
        let (lap, before) = match over.contains("iter_started") {
            true => (2, lap_1),
            false => (1, ""),
        };
        let journal = format!(
            r#"> run_started
> node_started plan#1
> node_completed plan#1 {{"read": {{"go": true, "items": ["a"]}}}}
> collection_started {{"region_id": "fan", "entry": "work", "members": ["work"], "total_items": 1}}
> node_completed fallback#1 {{"skipped": true, "source": "auto_skip_unreachable"}}
> node_started work#1
{before}{over}> node_started build#{lap}
> node_completed build#{lap}
> node_started check#{lap}
> node_completed check#{lap} {last}
> node_completed work#1
"#
        );
        let all = decided(&parsed(graph), &journal);
        let (_, end) = all.rsplit_once("> node_completed check").unwrap();
        let mut end = end.to_string();
        // Left open: whether a node the operator routes to waits for the collection too.
        if over.contains("force_route") {
            end = end.replace("  routes: start sum#1\n", "");
        }
        told += &format!("{over}> node_completed check{end}");
    }
    assert_str_eq!(
        told,
        r#"> node_completed check#1 {"read": {"verdict": "PASS"}}
> node_completed work#1
  barrier: CollectionDone { region_id: "fan" }, start sum#1
> loop_iter_started {"loop_node_id": "review", "iter": 2, "max_iter": 2}
> node_completed check#2 {"read": {"verdict": "FAIL"}}
  routes: park region_exhausted
> node_completed work#1
  barrier: CollectionDone { region_id: "fan" }, start sum#1
> command_issued {"command": "end_region", "region_id": "review"}
> node_completed check#1 {"read": {"verdict": "FAIL"}}
  routes: park region_ended_unrouted
> node_completed work#1
  barrier: CollectionDone { region_id: "fan" }, start sum#1
> command_issued {"command": "force_route", "from": "review", "target": "sum"}
> node_completed check#1 {"read": {"verdict": "FAIL"}}
> node_completed work#1
  barrier: CollectionDone { region_id: "fan" }, start sum#1
> command_issued {"command": "force_route", "from": "check", "target": "sum"}
> node_completed check#1 {"read": {"verdict": "FAIL"}}
> node_completed work#1
  barrier: CollectionDone { region_id: "fan" }, start sum#1
> node_completed check#1 {"read": {"verdict": "FAIL"}}
  routes: lap 2 of 2 in review, start build#2
> node_completed work#1
  barrier: CollectionDone { region_id: "fan" }
"#
    );
}

/// A `loop` node starts a lap once every node of its body is done with the current one, and a break
/// ends it at once.
#[test]
fn a_loop_node() {
    let graph = r#"
start -> lap
lap.body -> work
work -> check
check -> lap.break when {"done": {"eq": true}}
lap.done -> after
after -> end
node {"id": "lap", "type": "loop", "max_iter": 2, "inputs": [{"name": "in"}, {"name": "break"}], "outputs": [{"name": "body"}, {"name": "done"}]}
"#;
    decides(
        graph,
        r#"
> run_started
> loop_iter_started {"loop_node_id": "lap", "iter": 1, "max_iter": 2}
> node_started work#1
> node_completed work#1
  routes: start check#1
  ready: check
> node_started check#1
> node_completed check#1 {"read": {"done": false}}
  old loop: lap 2 of 2 in lap, start work#2
> loop_iter_started {"loop_node_id": "lap", "iter": 2, "max_iter": 2}
> node_started work#2
> node_completed work#2
  routes: start check#2
> node_started check#2
> node_completed check#2 {"read": {"done": false}}
  old loop: LoopMaxReached { loop_node_id: "lap", max_iter: 2 }, LoopDone { loop_node_id: "lap" }, start after#1
"#,
    );
    decides(
        graph,
        r#"
> run_started
> loop_iter_started {"loop_node_id": "lap", "iter": 1, "max_iter": 2}
> node_started work#1
> loop_break_received {"loop_node_id": "lap"}
  old loop: LoopDone { loop_node_id: "lap" }, start after#1
"#,
    );
}

/// A cap counts laps, and a collection has none: neither its pipeline nor the operator gives it one.
#[test]
fn a_collection_has_no_cost_cap() {
    let pipeline = parsed(
        r#"
start -> work
work -> end
loop {"id": "fan", "kind": "collection", "members": ["work"], "over": "items"}
"#,
    );
    let journal = r#"> run_started
> command_issued {"command": "set_region_max_cost", "region_id": "fan", "max_cost_usd": 1.0}"#;
    let run = project(&journal::events(journal)).unwrap();
    assert_eq!(run.region_max_cost_overrides["fan"], Some(1.0));
    let cap = effective_region_max_cost(&run, &pipeline.loops[0], &Fields::new());
    assert_eq!(cap, None);
}
