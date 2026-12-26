//! What the scheduler decides, over whole Runs (`play.rs` says how to read them). A new rule of
//! routing is a gesture in the play that goes through it, or a play of its own on another graph.

use crate::play::plays;

/// Every edge that matches fires. The convergence waits for the branches that fired, never for the
/// others, which are pruned down to it.
#[tokio::test(start_paused = true)]
async fn a_fan_out_that_converges() {
    const GRAPH: &str = r#"
start -> classify
classify -> security when {"security": {"eq": "high"}}
classify -> perf when {"perf": {"gte": "$BAR"}}
classify -> other else
classify -> always
classify.notes -> always.notes when {"perf": {"gte": 5}}
security -> join
perf -> join
other -> deeper
deeper -> join
always -> join
join -> end
set {"variables": {"BAR": 5}}
"#;
    plays(
        GRAPH,
        r#"
> launch
  node_started classify#1
> tick
> classify {"security": "high", "perf": 7}
  node_completed classify#1
  node_started security#1
     - in: read classify#1/out
  node_started perf#1
     - in: read classify#1/out
  node_started always#1
     - in: read classify#1/out
     - notes: read classify#1/notes
  node_completed other#1 {"reason":"structurally unreachable: every incoming edge to 'other' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  node_completed deeper#1 {"reason":"structurally unreachable: every incoming edge to 'deeper' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> perf
  node_completed perf#1
> always
  node_completed always#1
> tick
> security
  node_completed security#1
  node_started join#1
     - in: read security#1/out
     - in: read perf#1/out
     - in: not taken — the branch from its upstream deeper was not taken in this Run. Work without it.
     - in: read always#1/out
> join
  node_completed join#1
  run_completed
  (completed)
> tick
  (completed)
"#,
    )
    .await;
    // Left open: what a port reads when its edge did not fire and another one of the same node did.
    plays(
        GRAPH,
        r#"
> launch
  node_started classify#1
> classify {"security": "low", "perf": 4}
  node_completed classify#1
  node_started other#1
     - in: read classify#1/out
  node_started always#1
     - in: read classify#1/out
     - notes: ?
  node_completed security#1 {"reason":"structurally unreachable: every incoming edge to 'security' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  node_completed perf#1 {"reason":"structurally unreachable: every incoming edge to 'perf' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> always
  node_completed always#1
> other
  node_completed other#1
  node_started deeper#1
     - in: read other#1/out
> deeper
  node_completed deeper#1
  node_started join#1
     - in: not taken — the branch from its upstream security was not taken in this Run. Work without it.
     - in: not taken — the branch from its upstream perf was not taken in this Run. Work without it.
     - in: read deeper#1/out
     - in: read always#1/out
> join
  node_completed join#1
  run_completed
  (completed)
"#,
    )
    .await;
}

/// Over the cap of sessions a node waits, and starts in its turn when a slot is free.
#[tokio::test(start_paused = true)]
async fn nodes_that_wait_for_a_slot() {
    plays(
        r#"
start -> b
start -> a
start -> c
a -> end
b -> end
c -> end
"#,
        r#"
> cap 1
> launch
  node_started b#1
  node_waiting a#1 {"cap":1,"live_sessions":1}
  node_waiting c#1 {"cap":1,"live_sessions":1}
> tick
> b
  node_completed b#1
  node_started a#1
  node_waiting c#1 {"cap":1,"live_sessions":1}
> cap 3
> a
  node_completed a#1
  node_started c#1
> c
  node_completed c#1
  run_completed
  (completed)
"#,
    )
    .await;
    // The next lap of a loop waits too, and starts once a slot is free.
    plays(
        r#"
start -> build
start -> slow
build -> build when {"ok": {"eq": false}}
build -> end when {"ok": {"eq": true}}
slow -> end
loop {"id": "fix", "kind": "bounded", "members": ["build"], "max_iter": 3}
"#,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream build has produced nothing in this Run. Work without it.
  node_started slow#1
> cap 1
> build {"ok": false}
  node_completed build#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":3}
  node_waiting build#2 {"cap":1,"live_sessions":1}
  node_waiting build#2 {"cap":1,"live_sessions":1}
> tick
> slow
  node_completed slow#1
  node_started build#2
     - in: read build#1/out
> build {"ok": true}
  node_completed build#2
  run_completed
  (completed)
"#,
    )
    .await;
}

/// A node waits for every branch that may still feed it, the last one to answer included.
#[tokio::test(start_paused = true)]
async fn a_node_fed_by_two_branches() {
    const GRAPH: &str = r#"
start -> gen
start -> slow
gen -> spec when {"verdict": {"eq": "go"}}
spec -> build.must
slow -> build.may
gen -> end when {"verdict": {"neq": "go"}}
build -> end
node {"id": "build", "inputs": [{"name": "must", "required": true}, {"name": "may"}]}
"#;
    plays(
        GRAPH,
        r#"
> launch
  node_started gen#1
  node_started slow#1
> gen {"verdict": "go"}
  node_completed gen#1
  node_started spec#1
     - in: read gen#1/out
> slow
  node_completed slow#1
> spec
  node_completed spec#1
  node_started build#1
     - must: read spec#1/out
     - may: read slow#1/out
> build
  node_completed build#1
  run_completed
  (completed)
"#,
    )
    .await;
    // Its required input can no longer come: it is skipped, whatever else would feed it.
    plays(
        GRAPH,
        r#"
> launch
  node_started gen#1
  node_started slow#1
> gen {"verdict": "no"}
  node_completed gen#1
  node_completed build#1 {"reason":"required input 'must' of 'build' is unreachable: every edge feeding it is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  node_completed spec#1 {"reason":"structurally unreachable: every incoming edge to 'spec' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  run_completed
  (completed)
"#,
    )
    .await;
}

/// An edge of several ports reads the verdict of each by its name, and delivers them all.
#[tokio::test(start_paused = true)]
async fn an_edge_of_several_ports() {
    const GRAPH: &str = r#"
start -> gen
gen.spec+risk -> build when {"spec.ready": {"eq": true}, "risk.level": {"lt": 3}}
gen.spec+risk -> rework else
build -> end
rework -> end
"#;
    plays(
        GRAPH,
        r#"
> launch
  node_started gen#1
> gen {"spec": {"ready": true, "level": 9}, "risk": {"ready": false, "level": 2}}
  node_completed gen#1
  node_started build#1
     - spec: read gen#1/spec
     - risk: read gen#1/risk
  node_completed rework#1 {"reason":"structurally unreachable: every incoming edge to 'rework' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> build
  node_completed build#1
  run_completed
  (completed)
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started gen#1
> gen {"spec": {"ready": false, "level": 2}, "risk": {"ready": true, "level": 9}}
  node_completed gen#1
  node_started rework#1
     - spec: read gen#1/spec
     - risk: read gen#1/risk
  node_completed build#1 {"reason":"structurally unreachable: every incoming edge to 'build' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> rework
  node_completed rework#1
  run_completed
  (completed)
"#,
    )
    .await;
}

/// `End` waits for every branch that may still reach it, and for no dead one.
#[tokio::test(start_paused = true)]
async fn branches_that_all_reach_end() {
    const GRAPH: &str = r#"
start -> x
start -> y
x -> end
y -> z when {"verdict": {"eq": "go"}}
z -> end
"#;
    plays(
        GRAPH,
        r#"
> launch
  node_started x#1
  node_started y#1
> x
  node_completed x#1
> y {"verdict": "go"}
  node_completed y#1
  node_started z#1
     - in: read y#1/out
> z
  node_completed z#1
  run_completed
  (completed)
"#,
    )
    .await;
    // `z` is pruned last, then first.
    plays(GRAPH, r#"
> launch
  node_started x#1
  node_started y#1
> x
  node_completed x#1
> y {"verdict": "no"}
  node_completed y#1
  node_completed z#1 {"reason":"structurally unreachable: every incoming edge to 'z' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  run_completed
  (completed)
"#).await;
    plays(GRAPH, r#"
> launch
  node_started x#1
  node_started y#1
> y {"verdict": "no"}
  node_completed y#1
  node_completed z#1 {"reason":"structurally unreachable: every incoming edge to 'z' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> x
  node_completed x#1
  run_completed
  (completed)
"#).await;
}

/// A convergence entered by a guarded edge, released when its other branch dies.
#[tokio::test(start_paused = true)]
async fn a_pruned_branch_releases_a_guarded_convergence() {
    plays(
        r#"
start -> a
start -> b
a -> join when {"verdict": {"eq": "ok"}}
b -> p when {"verdict": {"eq": "go"}}
p -> join
join -> end
"#,
        r#"
> launch
  node_started a#1
  node_started b#1
> a {"verdict": "ok"}
  node_completed a#1
> tick
> b {"verdict": "no"}
  node_completed b#1
  node_completed p#1 {"reason":"structurally unreachable: every incoming edge to 'p' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  node_started join#1
     - in: read a#1/out
     - in: not taken — the branch from its upstream p was not taken in this Run. Work without it.
> join
  node_completed join#1
  run_completed
  (completed)
"#,
    )
    .await;
}

/// A convergence none of whose branches was taken is pruned with them.
#[tokio::test(start_paused = true)]
async fn a_convergence_whose_branches_all_die() {
    plays(
        r#"
start -> gen
gen -> a when {"go": {"eq": true}}
gen -> b when {"go": {"eq": true}}
gen -> end
a -> both
b -> both
both -> end
"#,
        r#"
> launch
  node_started gen#1
> gen {"go": false}
  node_completed gen#1
  node_completed a#1 {"reason":"structurally unreachable: every incoming edge to 'a' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  node_completed b#1 {"reason":"structurally unreachable: every incoming edge to 'b' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  node_completed both#1 {"reason":"structurally unreachable: every incoming edge to 'both' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  run_completed
  (completed)
"#,
    )
    .await;
}

/// No edge matches: the Run is parked, says what it read, and stays parked until the operator routes it.
#[tokio::test(start_paused = true)]
async fn a_node_whose_answer_no_edge_takes() {
    const GRAPH: &str = r#"
start -> gen
gen -> ok when {"verdict": {"eq": "pass"}}
gen -> fix when {"verdict": {"in": ["fail", "retry"]}, "score": {"lt": 3}}
ok -> end
fix -> end
"#;
    plays(
        GRAPH,
        r#"
> launch
  node_started gen#1
> gen {"verdict": "other"}
  node_completed gen#1
  run_interrupted {"reason":"unrouted: node 'gen' (iter 1) completed but conditional routing suppressed every path to End (no live branch reaches End). Candidate edges:\n  - gen.out -> ok  when verdict:   eq: pass  => not fired (read verdict=other)\n  - gen.out -> fix  when score:   lt: 3 verdict:   in:   - fail   - retry  => not fired (read score=<absent>, verdict=other)\nRoute it explicitly with force_route (source 'gen' -> a target), or adjust the verdict the edges read.","reason_code":"unrouted"}
  node_completed ok#1 {"reason":"structurally unreachable: every incoming edge to 'ok' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  node_completed fix#1 {"reason":"structurally unreachable: every incoming edge to 'fix' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  (awaiting_user)
> tick
  (awaiting_user)
> {"kind": "force_route", "from": "gen", "target": "end"}
  command_issued {"command":"force_route","from":"gen","target":"end"}
  command_issued {"command":"resume_run"}
  run_completed
  (completed)
  answered 200 ?
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started gen#1
> gen
  node_completed gen#1
  run_interrupted {"reason":"unrouted: node 'gen' (iter 1) completed but conditional routing suppressed every path to End (no live branch reaches End). Candidate edges:\n  - gen.out -> ok  when verdict:   eq: pass  => not fired (read verdict=<absent>)\n  - gen.out -> fix  when score:   lt: 3 verdict:   in:   - fail   - retry  => not fired (read score=<absent>, verdict=<absent>)\nRoute it explicitly with force_route (source 'gen' -> a target), or adjust the verdict the edges read.","reason_code":"unrouted"}
  node_completed ok#1 {"reason":"structurally unreachable: every incoming edge to 'ok' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  node_completed fix#1 {"reason":"structurally unreachable: every incoming edge to 'fix' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  (awaiting_user)
"#,
    )
    .await;
    // Routed by hand before it answers.
    plays(
        GRAPH,
        r#"
> launch
  node_started gen#1
> {"kind": "force_route", "from": "gen", "target": "fix"}
  command_issued {"command":"force_route","from":"gen","target":"fix"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> gen {"verdict": "other"}
  node_completed gen#1
  node_started fix#1
     - in: read gen#1/out
  node_completed ok#1 {"reason":"structurally unreachable: every incoming edge to 'ok' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> fix
  node_completed fix#1
  run_completed
  (completed)
"#,
    )
    .await;
    // Not parked while another branch runs.
    plays(
        r#"
start -> gen
start -> slow
gen -> both when {"verdict": {"eq": "pass"}}
slow -> both
both -> end
"#,
        r#"
> launch
  node_started gen#1
  node_started slow#1
> gen {"verdict": "other"}
  node_completed gen#1
> tick
> slow
  node_completed slow#1
  node_started both#1
     - in: not taken — the branch from its upstream gen was not taken in this Run. Work without it.
     - in: read slow#1/out
"#,
    )
    .await;
    // A branch that never reaches `End` runs on: the one that was not taken does not end the Run.
    plays(
        r#"
start -> gen
gen -> ok when {"verdict": {"eq": "pass"}}
gen -> other else
ok -> end
"#,
        r#"
> launch
  node_started gen#1
> gen {"verdict": "no"}
  node_completed gen#1
  node_started other#1
     - in: read gen#1/out
  node_completed ok#1 {"reason":"structurally unreachable: every incoming edge to 'ok' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  run_interrupted {"reason":"unrouted: 'ok' skipped because its branch was not taken, and no live branch reaches End any more. Route the Run explicitly with force_route (a completed node -> a target).","reason_code":"unrouted"}
  (awaiting_user)
> {"kind": "resume_run"}
  (awaiting_user)
  answered 200 {"noop":true,"ok":true,"reason":"run interrupted (awaiting user): unrouted: node 'gen' (iter 1) completed but conditional routing suppressed every path to End (no live branch reaches End). Candidate edges:\n  - gen.out -> ok  when verdict:   eq: pass  => not fired (read verdict=no)\n  - gen.out -> other  else  => FIRED\nRoute it explicitly with force_route (source 'gen' -> a target), or adjust the verdict the edges read."}
> other
  node_completed other#1
  (awaiting_user)
"#,
    )
    .await;
    // Each field a condition reads is told once.
    plays(
        r#"
start -> gen
gen -> ok when {"any": [{"verdict": {"eq": "a"}}, {"verdict": {"eq": "b"}}, {"score": {"gt": 3}}]}
ok -> end
"#,
        r#"
> launch
  node_started gen#1
> gen {"verdict": "c"}
  node_completed gen#1
  run_interrupted {"reason":"unrouted: node 'gen' (iter 1) completed but conditional routing suppressed every path to End (no live branch reaches End). Candidate edges:\n  - gen.out -> ok  when any: - verdict:     eq: a - verdict:     eq: b - score:     gt: 3  => not fired (read verdict=c, score=<absent>)\nRoute it explicitly with force_route (source 'gen' -> a target), or adjust the verdict the edges read.","reason_code":"unrouted"}
  node_completed ok#1 {"reason":"structurally unreachable: every incoming edge to 'ok' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  (awaiting_user)
"#,
    )
    .await;
}

/// The laps of a review loop: out by its exit, or parked at the bound until the operator decides.
#[tokio::test(start_paused = true)]
async fn a_review_loop() {
    const GRAPH: &str = r#"
start -> plan
plan -> build
build -> check
check -> build when {"verdict": {"eq": "FAIL"}}
check -> ship when {"verdict": {"eq": "PASS"}}
ship -> end
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": "$LAPS"}
node {"id": "aside", "on_demand": true}
set {"variables": {"LAPS": 2}}
"#;
    plays(
        GRAPH,
        r#"
> launch
  node_started plan#1
> plan
  node_completed plan#1
  loop_iter_started {"iter":1,"loop_node_id":"fix","max_iter":2}
  node_started build#1
     - in: read plan#1/out
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> check {"verdict": "FAIL"}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":2}
  node_started build#2
     - in: read plan#1/out
     - in: read check#1/out
> tick
> build
  node_completed build#2
  node_started check#2
     - in: read build#2/out
> check {"verdict": "PASS"}
  node_completed check#2
  node_started ship#1
     - in: read check#2/out
> ship
  node_completed ship#1
  run_completed
  (completed)
"#,
    )
    .await;
    // The bound, raised during a lap, then reached.
    plays(
        GRAPH,
        r#"
> launch
  node_started plan#1
> plan
  node_completed plan#1
  loop_iter_started {"iter":1,"loop_node_id":"fix","max_iter":2}
  node_started build#1
     - in: read plan#1/out
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> check {"verdict": "FAIL"}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":2}
  node_started build#2
     - in: read plan#1/out
     - in: read check#1/out
> build
  node_completed build#2
  node_started check#2
     - in: read build#2/out
> {"kind": "set_region_max_iter", "region_id": "fix", "max_iter": 3}
  command_issued {"command":"set_region_max_iter","max_iter":3,"region_id":"fix"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> check {"verdict": "FAIL"}
  node_completed check#2
  loop_iter_started {"iter":3,"loop_node_id":"fix","max_iter":3}
  node_started build#3
     - in: read plan#1/out
     - in: read check#2/out
> build
  node_completed build#3
  node_started check#3
     - in: read build#3/out
> check {"verdict": "FAIL"}
  node_completed check#3
  run_interrupted {"reason":"exhausted — unrouted: bounded region 'fix' reached max_iter 3 with the continuation condition still true and no matching exit edge. Exit edges:\n  - check.out -> ship  when verdict:   eq: PASS  => not fired (read verdict=FAIL)\nRaise the cap with set_region_max_iter, or route the exit with force_route (source 'fix' -> a target).","reason_code":"region_exhausted","region_id":"fix"}
  node_completed ship#1 {"reason":"structurally unreachable: every incoming edge to 'ship' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  (awaiting_user)
> tick
  (awaiting_user)
"#,
    )
    .await;
    // Closed by the operator during a lap: no other lap starts.
    // Left open: the end of the reason, which advises to raise the cap of a loop that is closed.
    plays(
        GRAPH,
        r#"
> launch
  node_started plan#1
> plan
  node_completed plan#1
  loop_iter_started {"iter":1,"loop_node_id":"fix","max_iter":2}
  node_started build#1
     - in: read plan#1/out
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> {"kind": "end_region", "region_id": "fix"}
  command_issued {"command":"end_region","region_id":"fix"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> check {"verdict": "FAIL"}
  node_completed check#1
  run_interrupted {"reason":"ended — unrouted: bounded region 'fix' was closed by end_region at iter 1 but no exit edge matched. Exit edges:\n  - check.out -> ship  when verdict:   eq: PASS  => not fired (read verdict=FAIL)\n?
  node_completed ship#1 {"reason":"structurally unreachable: every incoming edge to 'ship' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  (awaiting_user)
"#,
    )
    .await;
    // Out by hand during a lap.
    plays(
        GRAPH,
        r#"
> launch
  node_started plan#1
> plan
  node_completed plan#1
  loop_iter_started {"iter":1,"loop_node_id":"fix","max_iter":2}
  node_started build#1
     - in: read plan#1/out
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> {"kind": "force_route", "from": "fix", "target": "ship"}
  command_issued {"command":"force_route","from":"fix","target":"ship"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> check {"verdict": "FAIL"}
  node_completed check#1
  node_started ship#1
     - in: read check#1/out
> ship
  node_completed ship#1
  run_completed
  (completed)
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started plan#1
> plan
  node_completed plan#1
  loop_iter_started {"iter":1,"loop_node_id":"fix","max_iter":2}
  node_started build#1
     - in: read plan#1/out
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> {"kind": "force_route", "from": "fix", "target": "end"}
  command_issued {"command":"force_route","from":"fix","target":"end"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> check {"verdict": "FAIL"}
  node_completed check#1
  node_completed ship#1 {"reason":"structurally unreachable: every incoming edge to 'ship' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  run_completed
  (completed)
"#,
    )
    .await;
}

/// The operator comes back to a loop: one lap goes on from where it was, never two at once.
#[tokio::test(start_paused = true)]
async fn a_loop_taken_up_again() {
    const GRAPH: &str = r#"
start -> build
build -> check
check -> build when {"verdict": {"eq": "FAIL"}}
check -> end when {"verdict": {"eq": "PASS"}}
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 3}
"#;
    // A member taken up again on lap 3: it and what follows run lap 3 again, not lap 1.
    plays(
        r#"
start -> build
build -> test
test -> check
check -> build when {"verdict": {"eq": "FAIL"}}
check -> end when {"verdict": {"eq": "PASS"}}
loop {"id": "fix", "kind": "bounded", "members": ["build", "test", "check"], "max_iter": 3}
"#,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started test#1
     - in: read build#1/out
> test
  node_completed test#1
  node_started check#1
     - in: read test#1/out
> check {"verdict": "FAIL"}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":3}
  node_started build#2
     - in: read check#1/out
> build
  node_completed build#2
  node_started test#2
     - in: read build#2/out
> test
  node_completed test#2
  node_started check#2
     - in: read test#2/out
> check {"verdict": "FAIL"}
  node_completed check#2
  loop_iter_started {"iter":3,"loop_node_id":"fix","max_iter":3}
  node_started build#3
     - in: read check#2/out
> build
  node_completed build#3
  node_started test#3
     - in: read build#3/out
> test
  node_completed test#3
  node_started check#3
     - in: read test#3/out
> retry test
  node_stopped check#3 {"reason":"stopped_by_user"}
  node_invalidated check from lap 3, end, test from lap 3
  node_started test#3
     - in: read build#3/out
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"invalidated":["check","end"],"iter":3,"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":3,"node_id":"test"}]}
> test
  node_completed test#3
  node_started check#3
     - in: read test#3/out
> check {"verdict": "PASS"}
  node_completed check#3
  run_completed
  (completed)
"#,
    )
    .await;
    // Cancelled when the last member had answered, then the first, and nobody had read it.
    plays(
        GRAPH,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> {"kind": "pause_run"}
  run_paused
  (paused)
  answered 200 {"ok":true}
> check {"verdict": "FAIL"}
  node_completed check#1
  (paused)
> {"kind": "cancel_run"}
  run_halted {"command":"cancel_run","message":"cancelled"}
  (halted)
  answered 200 {"reason":"cancelled","status":"halted","stopped":[]}
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":3}
  node_started build#2
     - in: read check#1/out
  answered 200 {"ok":true,"spawned":[{"iter":2,"node_id":"build"}]}
> {"kind": "pause_run"}
  run_paused
  (paused)
  answered 200 {"ok":true}
> build
  node_completed build#2
  (paused)
> {"kind": "cancel_run"}
  run_halted {"command":"cancel_run","message":"cancelled"}
  (halted)
  answered 200 {"reason":"cancelled","status":"halted","stopped":[]}
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  node_started check#2
     - in: read build#2/out
  answered 200 {"ok":true,"spawned":[{"iter":2,"node_id":"check"}]}
> check {"verdict": "PASS"}
  node_completed check#2
  run_completed
  (completed)
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  run_completed
  (completed)
  answered 200 ?
"#,
    )
    .await;
}

/// The exit of a loop that gave up is an edge on `iter`; the exit it did not take is pruned.
#[tokio::test(start_paused = true)]
async fn a_loop_with_an_exit_for_its_last_lap() {
    plays(
        r#"
start -> build
build -> check
check -> build when {"verdict": {"neq": "PASS"}}
check -> ship when {"verdict": {"eq": "PASS"}}
check -> report when {"iter": {"gte": 2}, "verdict": {"neq": "PASS"}}
ship -> end
report -> end because "gave up on {node-id} at {iter}"
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 2}
"#,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> check {"verdict": "FAIL"}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":2}
  node_started build#2
     - in: read check#1/out
> build
  node_completed build#2
  node_started check#2
     - in: read build#2/out
> check {"verdict": "FAIL"}
  node_completed check#2
  node_started report#1
     - in: read check#2/out
  node_completed ship#1 {"reason":"structurally unreachable: every incoming edge to 'ship' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> report
  node_completed report#1
  run_halted {"message":"gave up on report at 1"}
  (halted)
"#,
    )
    .await;
    // That exit may be the end of the Run.
    plays(
        r#"
start -> build
build -> check
check -> build when {"verdict": {"neq": "PASS"}}
check -> ship when {"verdict": {"eq": "PASS"}}
check -> end when {"iter": {"gte": 2}, "verdict": {"neq": "PASS"}}
ship -> end
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 2}
"#,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> check {"verdict": "FAIL"}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":2}
  node_started build#2
     - in: read check#1/out
> build
  node_completed build#2
  node_started check#2
     - in: read build#2/out
> check {"verdict": "FAIL"}
  node_completed check#2
  node_completed ship#1 {"reason":"structurally unreachable: every incoming edge to 'ship' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  run_completed
  (completed)
"#,
    )
    .await;
}

/// A loop entered by two nodes, whose exit goes straight to `End` with a reason.
#[tokio::test(start_paused = true)]
async fn a_loop_entered_from_outside() {
    plays(
        r#"
start -> ask
ask -> dbg
dbg.repro+context -> tst
dbg.verdict -> impl when {"verdict": {"eq": "Bug"}}
dbg.verdict -> end else because "no bug: {verdict}"
impl -> tst
tst -> impl else
tst -> end when {"verdict": {"eq": "Pass"}}
loop {"id": "fix", "kind": "bounded", "members": ["impl", "tst"], "max_iter": 5}
"#,
        r#"
> launch
  node_started ask#1
> ask
  node_completed ask#1
  node_started dbg#1
     - in: read ask#1/out
> dbg {"verdict": "Bug"}
  node_completed dbg#1
  loop_iter_started {"iter":1,"loop_node_id":"fix","max_iter":5}
  node_started impl#1
     - in: read dbg#1/verdict
     - in: not available yet — its upstream tst has produced nothing in this Run. Work without it.
> impl
  node_completed impl#1
  node_started tst#1
     - repro: read dbg#1/repro
     - context: read dbg#1/context
     - in: read impl#1/out
> tst {"verdict": "Fail"}
  node_completed tst#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":5}
  node_started impl#2
     - in: read dbg#1/verdict
     - in: read tst#1/out
> impl
  node_completed impl#2
  node_started tst#2
     - repro: read dbg#1/repro
     - context: read dbg#1/context
     - in: read impl#2/out
> tst {"verdict": "Pass"}
  node_completed tst#2
  run_completed
  (completed)
"#,
    )
    .await;
    plays(
        r#"
start -> dbg
dbg.verdict -> end when {"verdict": {"eq": "Bug"}} because "a bug"
dbg.verdict -> end else because "no bug: {verdict}, {$WHO}"
set {"variables": {"WHO": "ask QA"}}
"#,
        r#"
> launch
  node_started dbg#1
> dbg {"verdict": "Works"}
  node_completed dbg#1
  run_halted {"message":"no bug: Works, ask QA"}
  (halted)
"#,
    )
    .await;
    plays(
        r#"
start -> build
build -> build else
build -> end when {"verdict": {"eq": "REJECT"}} because "rejected at lap {iter}"
loop {"id": "fix", "kind": "bounded", "members": ["build"], "max_iter": 3}
"#,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream build has produced nothing in this Run. Work without it.
> build {"verdict": "FAIL"}
  node_completed build#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":3}
  node_started build#2
     - in: read build#1/out
> build {"verdict": "REJECT"}
  node_completed build#2
  run_halted {"message":"rejected at lap 2"}
  (halted)
"#,
    )
    .await;
}

/// A member that runs on some laps only runs the lap of its region.
#[tokio::test(start_paused = true)]
async fn a_gate_reached_on_some_laps() {
    // Left open: what a way back gives when its node did not run on the last lap.
    plays(
        r#"
start -> a
a -> b
b -> gate when {"go": {"eq": "GO"}}
b -> a else
gate -> end when {"status": {"eq": "Validated"}}
gate -> a else
loop {"id": "r", "kind": "bounded", "members": ["a", "b", "gate"], "max_iter": 5}
"#,
        r#"
> launch
  node_started a#1
     - in: not available yet — its upstream b has produced nothing in this Run. Work without it.
     - in: not available yet — its upstream gate has produced nothing in this Run. Work without it.
> a
  node_completed a#1
  node_started b#1
     - in: read a#1/out
> b {"go": "NO"}
  node_completed b#1
  loop_iter_started {"iter":2,"loop_node_id":"r","max_iter":5}
  node_started a#2
     - in: read b#1/out
     - in: not available yet — its upstream gate has produced nothing in this Run. Work without it.
> a
  node_completed a#2
  node_started b#2
     - in: read a#2/out
> b {"go": "GO"}
  node_completed b#2
  node_started gate#2
     - in: read b#2/out
> gate {"status": "unhappy"}
  node_completed gate#2
  loop_iter_started {"iter":3,"loop_node_id":"r","max_iter":5}
  node_started a#3
     - in: not taken — the branch from its upstream b was not taken in this Run. Work without it.
     - in: read gate#2/out
> a
  node_completed a#3
  node_started b#3
     - in: read a#3/out
> b {"go": "NO"}
  node_completed b#3
  loop_iter_started {"iter":4,"loop_node_id":"r","max_iter":5}
  node_started a#4
     - in: read b#3/out
     - in: ?
> a
  node_completed a#4
  node_started b#4
     - in: read a#4/out
> b {"go": "GO"}
  node_completed b#4
  node_started gate#4
     - in: read b#4/out
> gate {"status": "Validated"}
  node_completed gate#4
  run_completed
  (completed)
"#,
    )
    .await;
    plays(
        r#"
start -> coder
coder -> reviewer
reviewer -> fixer when {"verdict": {"eq": "FAIL"}}
fixer -> coder else
reviewer -> sum when {"verdict": {"eq": "PASS"}}
reviewer -> escalate when {"verdict": {"eq": "BLOCKED"}}
sum -> end
escalate -> end
loop {"id": "r", "kind": "bounded", "members": ["coder", "reviewer", "fixer"], "max_iter": 3}
"#,
        r#"
> launch
  node_started coder#1
     - in: not available yet — its upstream fixer has produced nothing in this Run. Work without it.
> coder
  node_completed coder#1
  node_started reviewer#1
     - in: read coder#1/out
> reviewer {"verdict": "FAIL"}
  node_completed reviewer#1
  node_started fixer#1
     - in: read reviewer#1/out
> fixer
  node_completed fixer#1
  loop_iter_started {"iter":2,"loop_node_id":"r","max_iter":3}
  node_started coder#2
     - in: read fixer#1/out
> coder
  node_completed coder#2
  node_started reviewer#2
     - in: read coder#2/out
> reviewer {"verdict": "PASS"}
  node_completed reviewer#2
  node_started sum#1
     - in: read reviewer#2/out
  node_completed escalate#1 {"reason":"structurally unreachable: every incoming edge to 'escalate' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> sum
  node_completed sum#1
  run_completed
  (completed)
"#,
    )
    .await;
}

/// Two members send the lap back: one more lap starts, not two. Both leave to the same node.
#[tokio::test(start_paused = true)]
async fn two_edges_back_on_one_lap() {
    plays(
        r#"
start -> build
build -> test
build -> lint
test -> build when {"ok": {"eq": false}}
lint -> build when {"ok": {"eq": false}}
test -> report when {"iter": {"gte": 2}}
lint -> report when {"iter": {"gte": 2}}
report -> end
loop {"id": "fix", "kind": "bounded", "members": ["build", "test", "lint"], "max_iter": 2}
"#,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream test has produced nothing in this Run. Work without it.
     - in: not available yet — its upstream lint has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started test#1
     - in: read build#1/out
  node_started lint#1
     - in: read build#1/out
> test {"ok": false}
  node_completed test#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":2}
  node_started build#2
     - in: read test#1/out
     - in: not available yet — its upstream lint has produced nothing in this Run. Work without it.
> lint {"ok": false}
  node_completed lint#1
> build
  node_completed build#2
  node_started test#2
     - in: read build#2/out
  node_started lint#2
     - in: read build#2/out
> test {"ok": false}
  node_completed test#2
> lint {"ok": false}
  node_completed lint#2
  node_started report#1
     - in: read test#2/out
     - in: read lint#2/out
> report
  node_completed report#1
  run_completed
  (completed)
"#,
    )
    .await;
}

/// A cycle nobody bounded gets a region of its own, and a node may loop on itself.
#[tokio::test(start_paused = true)]
async fn cycles_without_a_region() {
    plays(
        r#"
start -> a
a -> a when {"again": {"eq": true}}
a -> b else
b -> a when {"back": {"eq": true}}
b -> end else
"#,
        r#"
> launch
  node_started a#1
     - in: not available yet — its upstream a has produced nothing in this Run. Work without it.
     - in: not available yet — its upstream b has produced nothing in this Run. Work without it.
> a {"again": true}
  node_completed a#1
  loop_iter_started {"iter":2,"loop_node_id":"loop-89c1707b5454bdc","max_iter":5}
  node_started a#2
     - in: read a#1/out
     - in: not available yet — its upstream b has produced nothing in this Run. Work without it.
> a {"again": false}
  node_completed a#2
  node_started b#2
     - in: read a#2/out
> b {"back": true}
  node_completed b#2
  loop_iter_started {"iter":3,"loop_node_id":"loop-89c1707b5454bdc","max_iter":5}
  node_started a#3
     - in: not taken — the branch from its upstream a was not taken in this Run. Work without it.
     - in: read b#2/out
> a {"again": false}
  node_completed a#3
  node_started b#3
     - in: read a#3/out
> b {"back": false}
  node_completed b#3
  run_completed
  (completed)
"#,
    )
    .await;
}

/// One lap per item, in any order; what follows waits for all of them. (A collection of several
/// members is deferred by ADR-0026: nothing here says what it does.)
#[tokio::test(start_paused = true)]
async fn a_collection() {
    const GRAPH: &str = r#"
start -> list
list -> work
list -> join
work -> join
work.notes -> join.notes
work -> log
join -> end
log -> end
loop {"id": "fan", "kind": "collection", "members": ["work"], "over": "items"}
"#;
    plays(
        GRAPH,
        r#"
> launch
  node_started list#1
> list {"items": ["a", {"b": 1}, 3]}
  node_completed list#1
  collection_started {"entry":"work","members":["work"],"region_id":"fan","total_items":3}
  node_started work#1
     item 1 of 3: a
     - in: read list#1/out
  node_started work#2
     item 2 of 3: b: 1
     - in: read list#1/out
  node_started work#3
     item 3 of 3: 3
     - in: read list#1/out
> tick
> work#2
  node_completed work#2
> work#1
  node_completed work#1
> tick
> work#3
  node_completed work#3
  collection_done {"region_id":"fan"}
  node_started join#1
     - in: read list#1/out
     - in (accumulated): read all of these files:
       - work#1/out
       - work#2/out
       - work#3/out
     - notes (accumulated): read all of these files:
       - work#1/notes
       - work#2/notes
       - work#3/notes
  node_started log#1
     - in (accumulated): read all of these files:
       - work#1/out
       - work#2/out
       - work#3/out
> join
  node_completed join#1
> log
  node_completed log#1
  run_completed
  (completed)
"#,
    )
    .await;
    // Nothing to fan out over: an empty list, no list at all, or what is not a list.
    // Left open: what a port is told after a collection that was empty.
    plays(
        GRAPH,
        r#"
> launch
  node_started list#1
> list {"items": []}
  node_completed list#1
  collection_empty {"region_id":"fan"}
  collection_done {"region_id":"fan"}
  node_started join#1
     - in: read list#1/out
     - in: ?
     - notes: ?
  node_started log#1
     - in: ?
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started list#1
> list {"other": 1}
  node_completed list#1
  collection_empty {"region_id":"fan"}
  collection_done {"region_id":"fan"}
  node_started join#1
     - in: read list#1/out
     - in: ?
     - notes: ?
  node_started log#1
     - in: ?
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started list#1
> list {"items": "two"}
  node_completed list#1
  collection_empty {"region_id":"fan"}
  collection_done {"region_id":"fan"}
  node_started join#1
     - in: read list#1/out
     - in: ?
     - notes: ?
  node_started log#1
     - in: ?
"#,
    )
    .await;
    plays(
        r#"
start -> list
list -> work
work -> end
loop {"id": "fan", "kind": "collection", "members": ["work"], "over": "items"}
"#,
        r#"
> launch
  node_started list#1
> list {"items": [1, 2]}
  node_completed list#1
  collection_started {"entry":"work","members":["work"],"region_id":"fan","total_items":2}
  node_started work#1
     item 1 of 2: 1
     - in: read list#1/out
  node_started work#2
     item 2 of 2: 2
     - in: read list#1/out
> work#1
  node_completed work#1
> work#2
  node_completed work#2
  collection_done {"region_id":"fan"}
  run_completed
  (completed)
"#,
    )
    .await;
}

/// The dataflow of HP-02: a review loop, a collection and a branch not taken feed one node.
#[tokio::test(start_paused = true)]
async fn a_loop_and_a_collection_into_one_convergence() {
    const GRAPH: &str = r#"
start -> planner
planner -> coder when {"route": {"eq": "go"}}
planner -> itemizer when {"route": {"eq": "go"}}
planner -> fallback else
coder -> reviewer
reviewer -> coder when {"verdict": {"eq": "FAIL"}}
reviewer -> sum when {"verdict": {"eq": "PASS"}}
itemizer -> sum.notes
fallback -> sum.notes
sum -> end
loop {"id": "review", "kind": "bounded", "members": ["coder", "reviewer"], "max_iter": 2}
loop {"id": "topics", "kind": "collection", "members": ["itemizer"], "over": "topics"}
"#;
    plays(
        GRAPH,
        r#"
> launch
  node_started planner#1
> planner {"route": "go", "topics": ["x", "y"]}
  node_completed planner#1
  loop_iter_started {"iter":1,"loop_node_id":"review","max_iter":2}
  node_started coder#1
     - in: read planner#1/out
     - in: not available yet — its upstream reviewer has produced nothing in this Run. Work without it.
  collection_started {"entry":"itemizer","members":["itemizer"],"region_id":"topics","total_items":2}
  node_started itemizer#1
     item 1 of 2: x
     - in: read planner#1/out
  node_started itemizer#2
     item 2 of 2: y
     - in: read planner#1/out
  node_completed fallback#1 {"reason":"structurally unreachable: every incoming edge to 'fallback' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> coder
  node_completed coder#1
  node_started reviewer#1
     - in: read coder#1/out
> itemizer#1
  node_completed itemizer#1
> itemizer#2
  node_completed itemizer#2
  collection_done {"region_id":"topics"}
> reviewer {"verdict": "FAIL"}
  node_completed reviewer#1
  loop_iter_started {"iter":2,"loop_node_id":"review","max_iter":2}
  node_started coder#2
     - in: read planner#1/out
     - in: read reviewer#1/out
> tick
> coder
  node_completed coder#2
  node_started reviewer#2
     - in: read coder#2/out
> reviewer {"verdict": "PASS"}
  node_completed reviewer#2
  node_started sum#1
     - in: read reviewer#2/out
     - notes (accumulated): read all of these files:
       - itemizer#1/out
       - itemizer#2/out
     - notes: not taken — the branch from its upstream fallback was not taken in this Run. Work without it.
> sum
  node_completed sum#1
  run_completed
  (completed)
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started planner#1
> planner {"route": "go", "topics": ["x"]}
  node_completed planner#1
  loop_iter_started {"iter":1,"loop_node_id":"review","max_iter":2}
  node_started coder#1
     - in: read planner#1/out
     - in: not available yet — its upstream reviewer has produced nothing in this Run. Work without it.
  collection_started {"entry":"itemizer","members":["itemizer"],"region_id":"topics","total_items":1}
  node_started itemizer#1
     item 1 of 1: x
     - in: read planner#1/out
  node_completed fallback#1 {"reason":"structurally unreachable: every incoming edge to 'fallback' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> coder
  node_completed coder#1
  node_started reviewer#1
     - in: read coder#1/out
> reviewer {"verdict": "PASS"}
  node_completed reviewer#1
> tick
> itemizer
  node_completed itemizer#1
  collection_done {"region_id":"topics"}
  node_started sum#1
     - in: read reviewer#1/out
     - notes (accumulated): read all of these files:
       - itemizer#1/out
     - notes: not taken — the branch from its upstream fallback was not taken in this Run. Work without it.
"#,
    )
    .await;
    // Closed on a FAIL, or exhausted, the loop no longer holds the convergence back.
    // Left open: the end of the reason, which advises to raise the cap of a loop that is closed.
    plays(
        GRAPH,
        r#"
> launch
  node_started planner#1
> planner {"route": "go", "topics": ["x"]}
  node_completed planner#1
  loop_iter_started {"iter":1,"loop_node_id":"review","max_iter":2}
  node_started coder#1
     - in: read planner#1/out
     - in: not available yet — its upstream reviewer has produced nothing in this Run. Work without it.
  collection_started {"entry":"itemizer","members":["itemizer"],"region_id":"topics","total_items":1}
  node_started itemizer#1
     item 1 of 1: x
     - in: read planner#1/out
  node_completed fallback#1 {"reason":"structurally unreachable: every incoming edge to 'fallback' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> coder
  node_completed coder#1
  node_started reviewer#1
     - in: read coder#1/out
> {"kind": "end_region", "region_id": "review"}
  command_issued {"command":"end_region","region_id":"review"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> reviewer {"verdict": "FAIL"}
  node_completed reviewer#1
  run_interrupted {"reason":"ended — unrouted: bounded region 'review' was closed by end_region at iter 1 but no exit edge matched. Exit edges:\n  - reviewer.out -> sum  when verdict:   eq: PASS  => not fired (read verdict=FAIL)\n?
  (awaiting_user)
> itemizer
  node_completed itemizer#1
  collection_done {"region_id":"topics"}
  node_started sum#1
     - in: not taken — the branch from its upstream reviewer was not taken in this Run. Work without it.
     - notes (accumulated): read all of these files:
       - itemizer#1/out
     - notes: not taken — the branch from its upstream fallback was not taken in this Run. Work without it.
  (awaiting_user)
"#,
    )
    .await;
    // The review has said FAIL and its next lap is not there yet: nobody starts the convergence.
    plays(
        GRAPH,
        r#"
> launch
  node_started planner#1
> planner {"route": "go", "topics": ["x"]}
  node_completed planner#1
  loop_iter_started {"iter":1,"loop_node_id":"review","max_iter":2}
  node_started coder#1
     - in: read planner#1/out
     - in: not available yet — its upstream reviewer has produced nothing in this Run. Work without it.
  collection_started {"entry":"itemizer","members":["itemizer"],"region_id":"topics","total_items":1}
  node_started itemizer#1
     item 1 of 1: x
     - in: read planner#1/out
  node_completed fallback#1 {"reason":"structurally unreachable: every incoming edge to 'fallback' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> coder
  node_completed coder#1
  node_started reviewer#1
     - in: read coder#1/out
> reviewer answers {"verdict": "FAIL"}
  node_completed reviewer#1
> itemizer
  node_completed itemizer#1
  collection_done {"region_id":"topics"}
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started planner#1
> planner {"route": "go", "topics": ["x"]}
  node_completed planner#1
  loop_iter_started {"iter":1,"loop_node_id":"review","max_iter":2}
  node_started coder#1
     - in: read planner#1/out
     - in: not available yet — its upstream reviewer has produced nothing in this Run. Work without it.
  collection_started {"entry":"itemizer","members":["itemizer"],"region_id":"topics","total_items":1}
  node_started itemizer#1
     item 1 of 1: x
     - in: read planner#1/out
  node_completed fallback#1 {"reason":"structurally unreachable: every incoming edge to 'fallback' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> coder
  node_completed coder#1
  node_started reviewer#1
     - in: read coder#1/out
> reviewer {"verdict": "FAIL"}
  node_completed reviewer#1
  loop_iter_started {"iter":2,"loop_node_id":"review","max_iter":2}
  node_started coder#2
     - in: read planner#1/out
     - in: read reviewer#1/out
> itemizer
  node_completed itemizer#1
  collection_done {"region_id":"topics"}
> tick
> coder
  node_completed coder#2
  node_started reviewer#2
     - in: read coder#2/out
> reviewer {"verdict": "PASS"}
  node_completed reviewer#2
  node_started sum#1
     - in: read reviewer#2/out
     - notes (accumulated): read all of these files:
       - itemizer#1/out
     - notes: not taken — the branch from its upstream fallback was not taken in this Run. Work without it.
"#,
    )
    .await;
    // Routed by hand, the loop is over at its next answer.
    plays(
        GRAPH,
        r#"
> launch
  node_started planner#1
> planner {"route": "go", "topics": ["x"]}
  node_completed planner#1
  loop_iter_started {"iter":1,"loop_node_id":"review","max_iter":2}
  node_started coder#1
     - in: read planner#1/out
     - in: not available yet — its upstream reviewer has produced nothing in this Run. Work without it.
  collection_started {"entry":"itemizer","members":["itemizer"],"region_id":"topics","total_items":1}
  node_started itemizer#1
     item 1 of 1: x
     - in: read planner#1/out
  node_completed fallback#1 {"reason":"structurally unreachable: every incoming edge to 'fallback' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> coder
  node_completed coder#1
  node_started reviewer#1
     - in: read coder#1/out
> itemizer
  node_completed itemizer#1
  collection_done {"region_id":"topics"}
> {"kind": "force_route", "from": "review", "target": "sum"}
  command_issued {"command":"force_route","from":"review","target":"sum"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> reviewer answers {"verdict": "FAIL"}
  node_completed reviewer#1
> tick
  node_started sum#1
     - in: read reviewer#1/out
     - notes (accumulated): read all of these files:
       - itemizer#1/out
     - notes: not taken — the branch from its upstream fallback was not taken in this Run. Work without it.
"#,
    )
    .await;
}

/// A node fed by a loop starts with the exit of the loop, not between two laps because its other
/// inputs are there.
#[tokio::test(start_paused = true)]
async fn a_node_held_while_a_loop_may_still_feed_it() {
    plays(
        r#"
start -> build
start -> other
build -> check
check -> build when {"verdict": {"eq": "FAIL"}}
check -> join when {"verdict": {"eq": "PASS"}}
other -> join
join -> end
start -> more
more -> free
free -> end
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 3}
"#,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
  node_started other#1
  node_started more#1
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> other
  node_completed other#1
> check {"verdict": "FAIL"}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":3}
  node_started build#2
     - in: read check#1/out
> tick
> more answers
  node_completed more#1
> tick
  node_started free#1
     - in: read more#1/out
> build
  node_completed build#2
  node_started check#2
     - in: read build#2/out
> check {"verdict": "PASS"}
  node_completed check#2
  node_started join#1
     - in: read check#2/out
     - in: read other#1/out
"#,
    )
    .await;
    // The same for a required input that the loop may still bring: the node is not skipped before the
    // last lap, nor started on its other input alone.
    const REQUIRED: &str = r#"
start -> build
start -> other
build -> check
check -> build when {"verdict": {"eq": "FAIL"}}
check -> join.must when {"verdict": {"eq": "PASS"}}
other -> join.may
join -> after
after -> end
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 2}
node {"id": "join", "inputs": [{"name": "must", "required": true}, {"name": "may"}]}
"#;
    plays(
        REQUIRED,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
  node_started other#1
> other
  node_completed other#1
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> check {"verdict": "FAIL"}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":2}
  node_started build#2
     - in: read check#1/out
> build
  node_completed build#2
  node_started check#2
     - in: read build#2/out
> check {"verdict": "PASS"}
  node_completed check#2
  node_started join#1
     - must: read check#2/out
     - may: read other#1/out
> join
  node_completed join#1
  node_started after#1
     - in: read join#1/out
> after
  node_completed after#1
  run_completed
  (completed)
"#,
    )
    .await;
    plays(
        REQUIRED,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
  node_started other#1
> other
  node_completed other#1
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> check {"verdict": "FAIL"}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":2}
  node_started build#2
     - in: read check#1/out
> build
  node_completed build#2
  node_started check#2
     - in: read build#2/out
> check {"verdict": "FAIL"}
  node_completed check#2
  run_interrupted {"reason":"exhausted — unrouted: bounded region 'fix' reached max_iter 2 with the continuation condition still true and no matching exit edge. Exit edges:\n  - check.out -> join  when verdict:   eq: PASS  => not fired (read verdict=FAIL)\nRaise the cap with set_region_max_iter, or route the exit with force_route (source 'fix' -> a target).","reason_code":"region_exhausted","region_id":"fix"}
  node_completed join#1 {"reason":"required input 'must' of 'join' is unreachable: every edge feeding it is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  node_completed after#1 {"reason":"structurally unreachable: every incoming edge to 'after' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  (awaiting_user)
"#,
    )
    .await;
}

/// A Run parked on one loop is still told of the other one.
#[tokio::test(start_paused = true)]
async fn two_loops_at_their_bound() {
    plays(
        r#"
start -> a
start -> b
a -> a when {"ok": {"eq": false}}
a -> end when {"ok": {"eq": true}}
b -> b when {"ok": {"eq": false}}
b -> end when {"ok": {"eq": true}}
loop {"id": "first", "kind": "bounded", "members": ["a"], "max_iter": 1}
loop {"id": "second", "kind": "bounded", "members": ["b"], "max_iter": 1}
"#,
        r#"
> launch
  node_started a#1
     - in: not available yet — its upstream a has produced nothing in this Run. Work without it.
  node_started b#1
     - in: not available yet — its upstream b has produced nothing in this Run. Work without it.
> a {"ok": false}
  node_completed a#1
  run_interrupted {"reason":"exhausted — unrouted: bounded region 'first' reached max_iter 1 with the continuation condition still true and no matching exit edge. Exit edges:\n  - a.out -> end  when ok:   eq: true  => not fired (read ok=false)\nRaise the cap with set_region_max_iter, or route the exit with force_route (source 'first' -> a target).","reason_code":"region_exhausted","region_id":"first"}
  (awaiting_user)
> b {"ok": false}
  node_completed b#1
  run_interrupted {"reason":"exhausted — unrouted: bounded region 'second' reached max_iter 1 with the continuation condition still true and no matching exit edge. Exit edges:\n  - b.out -> end  when ok:   eq: true  => not fired (read ok=false)\nRaise the cap with set_region_max_iter, or route the exit with force_route (source 'second' -> a target).","reason_code":"region_exhausted","region_id":"second"}
  (awaiting_user)
"#,
    )
    .await;
}

/// The scheduler looks at a Run that waits for its user, not at one that is over.
#[tokio::test(start_paused = true)]
async fn a_run_that_waits_or_is_over() {
    const GRAPH: &str = "start -> a\nstart -> b\na -> c\nb -> end\nc -> end";
    plays(
        GRAPH,
        r#"
> launch
  node_started a#1
  node_started b#1
> node_awaiting_user b#1 {"cause": "declared"}
  node_awaiting_user b#1 {"cause":"declared"}
  (awaiting_user)
> a answers
  node_completed a#1
  (awaiting_user)
> tick
  node_started c#1
     - in: read a#1/out
  (awaiting_user)
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started a#1
  node_started b#1
> a answers
  node_completed a#1
> run_failed
  run_failed
  (failed)
> tick
  (failed)
"#,
    )
    .await;
}

/// The cost cap of a loop is read when a lap would start, after its bound.
#[tokio::test(start_paused = true)]
async fn a_loop_with_a_budget() {
    const GRAPH: &str = r#"
start -> build
build -> check
check -> build when {"verdict": {"eq": "FAIL"}}
check -> end when {"verdict": {"eq": "PASS"}}
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 4, "max_cost_usd": "$CAP"}
set {"variables": {"CAP": 2.5}}
"#;
    plays(
        GRAPH,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> cost fix 2.49
> check {"verdict": "FAIL"}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":4}
  node_started build#2
     - in: read check#1/out
> build
  node_completed build#2
  node_started check#2
     - in: read build#2/out
> cost fix 2.5
> check {"verdict": "FAIL"}
  node_completed check#2
  run_interrupted {"reason":"budget reached: bounded region 'fix' reached its cost cap: $2.50 spent of $2.50 after lap 2/4. Its exit was not followed. Raise the cap with set_region_max_cost (max_cost_usd), route the exit with force_route (source 'fix' -> a target), or end the region with end_region.","reason_code":"region_budget_exhausted","region_id":"fix"}
  (awaiting_user)
> {"kind": "set_region_max_cost", "region_id": "fix", "max_cost_usd": 20}
  command_issued {"command":"set_region_max_cost","max_cost_usd":20.0,"region_id":"fix"}
  command_issued {"command":"resume_run"}
  loop_iter_started {"iter":3,"loop_node_id":"fix","max_iter":4}
  node_started build#3
     - in: read check#2/out
  answered 200 {"ok":true,"spawned":[{"iter":3,"node_id":"build"}]}
> build
  node_completed build#3
  node_started check#3
     - in: read build#3/out
> cost fix 20.126 partial
> check {"verdict": "FAIL"}
  node_completed check#3
  run_interrupted {"reason":"budget reached: bounded region 'fix' reached its cost cap: ~$20.13 spent of $20 after lap 3/4 (partial cost: a member execution has no readable cost, so the known part is a lower bound). Its exit was not followed. Raise the cap with set_region_max_cost (max_cost_usd), route the exit with force_route (source 'fix' -> a target), or end the region with end_region.","reason_code":"region_budget_exhausted","region_id":"fix"}
  (awaiting_user)
> {"kind": "set_region_max_cost", "region_id": "fix", "max_cost_usd": null}
  command_issued {"command":"set_region_max_cost","max_cost_usd":null,"region_id":"fix"}
  command_issued {"command":"resume_run"}
  loop_iter_started {"iter":4,"loop_node_id":"fix","max_iter":4}
  node_started build#4
     - in: read check#3/out
  answered 200 {"ok":true,"spawned":[{"iter":4,"node_id":"build"}]}
> build
  node_completed build#4
  node_started check#4
     - in: read build#4/out
> check {"verdict": "FAIL"}
  node_completed check#4
  run_interrupted {"reason":"exhausted — unrouted: bounded region 'fix' reached max_iter 4 with the continuation condition still true and no matching exit edge. Exit edges:\n  - check.out -> end  when verdict:   eq: PASS  => not fired (read verdict=FAIL)\nRaise the cap with set_region_max_iter, or route the exit with force_route (source 'fix' -> a target).","reason_code":"region_exhausted","region_id":"fix"}
  (awaiting_user)
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> cost fix unknown
> check {"verdict": "FAIL"}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":4}
  node_started build#2
     - in: read check#1/out
> {"kind": "set_region_max_cost", "region_id": "fix", "max_cost_usd": 0.005}
  command_issued {"command":"set_region_max_cost","max_cost_usd":0.005,"region_id":"fix"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> build
  node_completed build#2
  node_started check#2
     - in: read build#2/out
> cost fix 0.0061
> check {"verdict": "FAIL"}
  node_completed check#2
  run_interrupted {"reason":"budget reached: bounded region 'fix' reached its cost cap: $0.0061 spent of $0.0050 after lap 2/4. Its exit was not followed. Raise the cap with set_region_max_cost (max_cost_usd), route the exit with force_route (source 'fix' -> a target), or end the region with end_region.","reason_code":"region_budget_exhausted","region_id":"fix"}
  (awaiting_user)
> cost fix 1
  (awaiting_user)
> {"kind": "set_region_max_cost", "region_id": "fix", "max_cost_usd": 0.01}
  command_issued {"command":"set_region_max_cost","max_cost_usd":0.01,"region_id":"fix"}
  command_issued {"command":"resume_run"}
  run_interrupted {"reason":"budget reached: bounded region 'fix' reached its cost cap: $1.00 spent of $0.01 after lap 2/4. Its exit was not followed. Raise the cap with set_region_max_cost (max_cost_usd), route the exit with force_route (source 'fix' -> a target), or end the region with end_region.","reason_code":"region_budget_exhausted","region_id":"fix"}
  (awaiting_user)
  answered 200 ?
"#,
    )
    .await;
    // Over the cap, the exit is still followed: only another lap costs more.
    plays(
        GRAPH,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> cost fix 5
> check {"verdict": "PASS"}
  node_completed check#1
  run_completed
  (completed)
"#,
    )
    .await;
    // Closed by the operator instead of being raised.
    // Left open: the reason, which names `build` and the edge it took, and says nothing of the loop.
    plays(
        GRAPH,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> cost fix 3
> check {"verdict": "FAIL"}
  node_completed check#1
  run_interrupted {"reason":"budget reached: bounded region 'fix' reached its cost cap: $3.00 spent of $2.50 after lap 1/4. Its exit was not followed. Raise the cap with set_region_max_cost (max_cost_usd), route the exit with force_route (source 'fix' -> a target), or end the region with end_region.","reason_code":"region_budget_exhausted","region_id":"fix"}
  (awaiting_user)
> {"kind": "end_region", "region_id": "fix"}
  command_issued {"command":"end_region","region_id":"fix"}
  command_issued {"command":"resume_run"}
  run_interrupted {"reason":"?
  (awaiting_user)
  answered 200 ?
"#,
    )
    .await;
    // Closed before it reads its cost: it looks for its exit, not at its budget.
    plays(
        GRAPH,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> cost fix 3
> {"kind": "end_region", "region_id": "fix"}
  command_issued {"command":"end_region","region_id":"fix"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> check {"verdict": "FAIL"}
  node_completed check#1
  run_interrupted {"reason":"ended — unrouted: bounded region 'fix' was closed by end_region at iter 1 but no exit edge matched. Exit edges:\n  - check.out -> end  when verdict:   eq: PASS  => not fired (read verdict=FAIL)\n?
  (awaiting_user)
"#,
    )
    .await;
    // A loop nobody has counted yet goes on. The exit for the last lap is not the one of the budget.
    plays(
        r#"
start -> build
build -> check
check -> build when {"verdict": {"eq": "FAIL"}}
check -> end when {"verdict": {"eq": "PASS"}}
check -> report when {"iter": {"gte": 4}}
report -> end
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 4, "max_cost_usd": 2.5}
"#,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> check {"verdict": "FAIL"}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":4}
  node_started build#2
     - in: read check#1/out
> build
  node_completed build#2
  node_started check#2
     - in: read build#2/out
> cost fix 3 estimated
> check {"verdict": "FAIL"}
  node_completed check#2
  run_interrupted {"reason":"budget reached: bounded region 'fix' reached its cost cap: ~$3.00 spent of $2.50 after lap 2/4. Its exit was not followed. Raise the cap with set_region_max_cost (max_cost_usd), route the exit with force_route (source 'fix' -> a target), or end the region with end_region.","reason_code":"region_budget_exhausted","region_id":"fix"}
  (awaiting_user)
> tick
  (awaiting_user)
"#,
    )
    .await;
    // A loop without a cap costs what it wants; the operator gives it one, then takes it back. At the
    // last lap the bound is what stops it.
    plays(
        r#"
start -> build
build -> build when {"ok": {"eq": false}}
build -> end when {"ok": {"eq": true}}
loop {"id": "fix", "kind": "bounded", "members": ["build"], "max_iter": 3}
"#,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream build has produced nothing in this Run. Work without it.
> cost fix 9
> build {"ok": false}
  node_completed build#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":3}
  node_started build#2
     - in: read build#1/out
> {"kind": "set_region_max_cost", "region_id": "fix", "max_cost_usd": 2}
  command_issued {"command":"set_region_max_cost","max_cost_usd":2.0,"region_id":"fix"}
  answered 200 ?
> build {"ok": false}
  node_completed build#2
  run_interrupted {"reason":"budget reached: bounded region 'fix' reached its cost cap: $9.00 spent of $2 after lap 2/3. Its exit was not followed. Raise the cap with set_region_max_cost (max_cost_usd), route the exit with force_route (source 'fix' -> a target), or end the region with end_region.","reason_code":"region_budget_exhausted","region_id":"fix"}
  (awaiting_user)
> {"kind": "set_region_max_cost", "region_id": "fix", "max_cost_usd": null}
  command_issued {"command":"set_region_max_cost","max_cost_usd":null,"region_id":"fix"}
  command_issued {"command":"resume_run"}
  loop_iter_started {"iter":3,"loop_node_id":"fix","max_iter":3}
  node_started build#3
     - in: read build#2/out
  answered 200 {"ok":true,"spawned":[{"iter":3,"node_id":"build"}]}
> {"kind": "set_region_max_cost", "region_id": "fix", "max_cost_usd": 2}
  command_issued {"command":"set_region_max_cost","max_cost_usd":2.0,"region_id":"fix"}
  answered 200 ?
> build {"ok": false}
  node_completed build#3
  run_interrupted {"reason":"exhausted — unrouted: bounded region 'fix' reached max_iter 3 with the continuation condition still true and no matching exit edge. Exit edges:\n  - build.out -> end  when ok:   eq: true  => not fired (read ok=false)\nRaise the cap with set_region_max_iter, or route the exit with force_route (source 'fix' -> a target).","reason_code":"region_exhausted","region_id":"fix"}
  (awaiting_user)
"#,
    )
    .await;
}

/// `start -> end` ends at once a Run that starts no node. A Run that waits for what it started ends with
/// its last node: one that did not end well keeps it open, and the next look hands it to the operator.
/// Left open: a Run that starts a node and does not have the option to wait for it.
#[tokio::test(start_paused = true)]
async fn start_wired_to_end() {
    plays(
        "\nstart -> end\n",
        r#"
> launch
  run_completed
  (completed)
> tick
  (completed)
"#,
    )
    .await;
    plays(
        r#"
start -> end because "nothing to do"
node {"id": "aside", "on_demand": true}
aside -> end
"#,
        r#"
> launch
  run_halted {"message":"nothing to do"}
  (halted)
"#,
    )
    .await;
    const WAITS: &str = r#"
start -> end
start -> a
set {"wait_for_started_nodes": true}
"#;
    plays(
        WAITS,
        r#"
> launch
  node_started a#1
> tick
> a
  node_completed a#1
  run_completed
  (completed)
"#,
    )
    .await;
    plays(
        WAITS,
        r#"
> launch
  node_started a#1
> {"kind": "kill_node", "node_id": "a", "iter": 1}
  node_failed a#1 {"reason":"killed via kill_node command","source":"kill_node"}
  command_issued a#1 {"command":"kill_node","iter":1,"node_id":"a"}
  answered 200 {"ok":true}
> tick
> sweep
  run_interrupted {"reason":"run_stalled: no live node and nothing schedulable; blocked behind: a","reason_code":"run_stalled"}
  (awaiting_user)
"#,
    )
    .await;
    plays(
        WAITS,
        r#"
> launch
  node_started a#1
> stop a
  node_stopped a#1 {"reason":"stopped_by_user"}
  answered 200 {"ok":true}
> tick
> sweep
  run_interrupted {"reason":"run_stalled: no live node and nothing schedulable; blocked behind: a","reason_code":"run_stalled"}
  (awaiting_user)
"#,
    )
    .await;
}

/// A node launched by hand only: no edge starts it, nothing waits for it, and once it ran it feeds
/// what has not started yet.
#[tokio::test(start_paused = true)]
async fn a_node_on_demand() {
    const GRAPH: &str = r#"
start -> work
work -> review.code
aside -> review.notes
review -> end
aside -> late
work -> gated when {"never": {"eq": true}}
work -> fed
node {"id": "aside", "on_demand": true}
node {"id": "gated", "on_demand": true}
node {"id": "fed", "on_demand": true}
node {"id": "lonely", "on_demand": true}
"#;
    // Launched once the Run is over, it takes it up again; what ran does not run again.
    plays(
        GRAPH,
        r#"
> launch
  node_started work#1
> tick
> work
  node_completed work#1
  node_started review#1
     - code: read work#1/out
     - notes: not available yet — its upstream aside has produced nothing in this Run. Work without it.
> review
  node_completed review#1
  run_completed
  (completed)
> {"kind": "start_node", "node_id": "aside"}
  command_issued {"command":"reopen_run"}
  command_issued aside {"command":"start_node","node_id":"aside","override_ports":null}
  node_started aside#1
  answered 200 {"iter":1,"ok":true}
> aside
  node_completed aside#1
  node_started late#1
     - in: read aside#1/out
> late
  node_completed late#1
  run_completed
  (completed)
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started work#1
> {"kind": "start_node", "node_id": "aside"}
  command_issued aside {"command":"start_node","node_id":"aside","override_ports":null}
  node_started aside#1
  answered 200 {"iter":1,"ok":true}
> work
  node_completed work#1
> aside
  node_completed aside#1
  node_started review#1
     - code: read work#1/out
     - notes: read aside#1/out
  node_started late#1
     - in: read aside#1/out
> tick
> late
  node_completed late#1
> review
  node_completed review#1
  run_completed
  (completed)
"#,
    )
    .await;
    // It reads what its producer has, or says it has nothing yet.
    plays(
        r#"
start -> work
work -> end
work -> aside
node {"id": "aside", "on_demand": true}
"#,
        r#"
> launch
  node_started work#1
> {"kind": "start_node", "node_id": "aside"}
  command_issued aside {"command":"start_node","node_id":"aside","override_ports":null}
  node_started aside#1
     - in: not available yet — its upstream work has produced nothing in this Run. Work without it.
  answered 200 {"iter":1,"ok":true}
> aside
  node_completed aside#1
> work
  node_completed work#1
  run_completed
  (completed)
> retry aside
  command_issued {"command":"reopen_run"}
  node_invalidated aside
  node_started aside#2
     - in: read work#1/out
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"invalidated":[],"iter":2,"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":2,"node_id":"aside"}]}
"#,
    )
    .await;
    // Without the option, a Run ends at `End`, whatever still runs.
    plays(
        r#"
start -> work
work -> end
node {"id": "aside", "on_demand": true}
"#,
        r#"
> launch
  node_started work#1
> {"kind": "start_node", "node_id": "aside"}
  command_issued aside {"command":"start_node","node_id":"aside","override_ports":null}
  node_started aside#1
  answered 200 {"iter":1,"ok":true}
> work
  node_completed work#1
  run_completed
  (completed)
"#,
    )
    .await;
}

/// The option holds `End` back until the nodes that started are done, whatever led to it.
#[tokio::test(start_paused = true)]
async fn end_waits_for_the_started_nodes() {
    const GRAPH: &str = r#"
start -> a
start -> slow
a -> end when {"ok": {"eq": true}}
a -> end when {"ok": {"eq": false}} because "a said {ok}"
aside -> end
node {"id": "aside", "on_demand": true}
set {"wait_for_started_nodes": true}
"#;
    plays(
        GRAPH,
        r#"
> launch
  node_started a#1
  node_started slow#1
> a {"ok": true}
  node_completed a#1
> {"kind": "start_node", "node_id": "aside"}
  command_issued aside {"command":"start_node","node_id":"aside","override_ports":null}
  node_started aside#1
  answered 200 {"iter":1,"ok":true}
> slow
  node_completed slow#1
> aside
  node_completed aside#1
  run_completed
  (completed)
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started a#1
  node_started slow#1
> a {"ok": false}
  node_completed a#1
> tick
> slow
  node_completed slow#1
  run_halted {"message":"a said false"}
  (halted)
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started a#1
  node_started slow#1
> {"kind": "force_route", "from": "a", "target": "end"}
  command_issued {"command":"force_route","from":"a","target":"end"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> a {"ok": "neither"}
  node_completed a#1
> stop slow
  node_stopped slow#1 {"reason":"stopped_by_user"}
  run_completed
  (completed)
  answered 200 {"ok":true}
"#,
    )
    .await;
    // The node that leads to `End` starts another one.
    plays(
        r#"
start -> a
a -> end
a -> log when {"ok": {"eq": true}}
set {"wait_for_started_nodes": true}
"#,
        r#"
> launch
  node_started a#1
> a {"ok": true}
  node_completed a#1
  node_started log#1
     - in: read a#1/out
> log
  node_completed log#1
  run_completed
  (completed)
"#,
    )
    .await;
    // Sent to `End` by hand, before it says no or after, it waits all the same, and the way is not asked
    // for again (CORE-669).
    plays(
        r#"
start -> a
start -> slow
a -> b when {"ok": {"eq": true}}
b -> end
set {"wait_for_started_nodes": true}
"#,
        r#"
> launch
  node_started a#1
  node_started slow#1
> a {"ok": false}
  node_completed a#1
  run_interrupted {"reason":"unrouted: node 'a' (iter 1) completed but conditional routing suppressed every path to End (no live branch reaches End). Candidate edges:\n  - a.out -> b  when ok:   eq: true  => not fired (read ok=false)\nRoute it explicitly with force_route (source 'a' -> a target), or adjust the verdict the edges read.","reason_code":"unrouted"}
  node_completed b#1 {"reason":"structurally unreachable: every incoming edge to 'b' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  (awaiting_user)
> {"kind": "force_route", "from": "a", "target": "end"}
  command_issued {"command":"force_route","from":"a","target":"end"}
  command_issued {"command":"resume_run"}
  answered 200 ?
> tick
> slow
  node_completed slow#1
  run_completed
  (completed)
> tick
  (completed)
"#,
    )
    .await;
    plays(
        r#"
start -> a
start -> slow
a -> b when {"ok": {"eq": true}}
b -> end
set {"wait_for_started_nodes": true}
"#,
        r#"
> launch
  node_started a#1
  node_started slow#1
> {"kind": "force_route", "from": "a", "target": "end"}
  command_issued {"command":"force_route","from":"a","target":"end"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> a {"ok": false}
  node_completed a#1
  node_completed b#1 {"reason":"structurally unreachable: every incoming edge to 'b' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> tick
> slow
  node_completed slow#1
  run_completed
  (completed)
> tick
  (completed)
"#,
    )
    .await;
    // A route forced to `End` counts like an edge.
    plays(
        r#"
start -> a
start -> slow
aside -> end
node {"id": "aside", "on_demand": true}
set {"wait_for_started_nodes": true}
"#,
        r#"
> launch
  node_started a#1
  node_started slow#1
> {"kind": "force_route", "from": "a", "target": "end"}
  command_issued {"command":"force_route","from":"a","target":"end"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> a
  node_completed a#1
> tick
> slow
  node_completed slow#1
  run_completed
  (completed)
"#,
    )
    .await;
    // One edge that halts wins over the ones that complete.
    plays(
        r#"
start -> a
start -> b
start -> slow
a -> end
b -> end because "b said no"
set {"wait_for_started_nodes": true}
"#,
        r#"
> launch
  node_started a#1
  node_started b#1
  node_started slow#1
> a
  node_completed a#1
> b
  node_completed b#1
> slow
  node_completed slow#1
  run_halted {"message":"b said no"}
  (halted)
"#,
    )
    .await;
}

/// The control nodes of the files `pdo migrate` has not rewritten.
#[tokio::test(start_paused = true)]
async fn old_switch_and_loop_nodes() {
    // A switch reads its inputs once they are all there, and may enter a loop.
    plays(
        r#"
start -> a
start -> b
a -> sw
b -> sw
sw.again -> lap
sw.default -> end
lap.body -> work
work -> end
node {"id": "a", "outputs": [{"name": "out", "frontmatter": {"verdict": {"type": "string"}}}]}
node {"id": "b", "outputs": [{"name": "out", "frontmatter": {"verdict": {"type": "string"}}}]}
node {"id": "sw", "type": "switch", "inputs": [{"name": "in"}], "outputs": [{"name": "again", "when": {"verdict": {"eq": "FAIL"}}}, {"name": "default"}]}
node {"id": "lap", "type": "loop", "max_iter": 2, "inputs": [{"name": "in"}, {"name": "break"}], "outputs": [{"name": "body"}, {"name": "done"}]}
"#,
        r#"
> launch
  node_started a#1
  node_started b#1
> a {"verdict": "FAIL"}
  node_completed a#1
> b {"verdict": "FAIL"}
  node_completed b#1
  switch_routed {"chosen_branch":"again","node_id":"sw"}
  loop_iter_started {"iter":1,"loop_node_id":"lap","max_iter":2}
  node_started work#1
     - in: not available yet — its upstream lap has produced nothing in this Run. Work without it.
"#,
    )
    .await;
    // It waits for the node before it.
    plays(
        r#"
start -> plan
plan -> lap
lap.body -> work
lap.done -> end
node {"id": "lap", "type": "loop", "max_iter": 1, "inputs": [{"name": "in"}, {"name": "break"}], "outputs": [{"name": "body"}, {"name": "done"}]}
"#,
        r#"
> launch
  node_started plan#1
> tick
> plan
  node_completed plan#1
  loop_iter_started {"iter":1,"loop_node_id":"lap","max_iter":1}
  node_started work#1
     - in: not available yet — its upstream lap has produced nothing in this Run. Work without it.
"#,
    )
    .await;
    const LOOP: &str = r#"
start -> lap
lap.body -> work
work -> check
check -> lap.break when {"done": {"eq": true}}
lap.done -> after
after -> end
node {"id": "lap", "type": "loop", "max_iter": 2, "inputs": [{"name": "in"}, {"name": "break"}], "outputs": [{"name": "body"}, {"name": "done"}]}
"#;
    plays(
        LOOP,
        r#"
> launch
  loop_iter_started {"iter":1,"loop_node_id":"lap","max_iter":2}
  node_started work#1
     - in: not available yet — its upstream lap has produced nothing in this Run. Work without it.
> work
  node_completed work#1
  node_started check#1
     - in: read work#1/out
> check {"done": true}
  node_completed check#1
  loop_break_received {"loop_node_id":"lap"}
  loop_done {"loop_node_id":"lap"}
  node_started after#1
     - in: not available yet — its upstream lap has produced nothing in this Run. Work without it.
> after
  node_completed after#1
  run_completed
  (completed)
"#,
    )
    .await;
    plays(
        LOOP,
        r#"
> launch
  loop_iter_started {"iter":1,"loop_node_id":"lap","max_iter":2}
  node_started work#1
     - in: not available yet — its upstream lap has produced nothing in this Run. Work without it.
> work
  node_completed work#1
  node_started check#1
     - in: read work#1/out
> check {"done": false}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"lap","max_iter":2}
  node_started work#2
     - in: not available yet — its upstream lap has produced nothing in this Run. Work without it.
> work
  node_completed work#2
  node_started check#2
     - in: read work#2/out
> check {"done": false}
  node_completed check#2
  loop_max_reached {"loop_node_id":"lap","max_iter":2}
  loop_done {"loop_node_id":"lap"}
  node_started after#1
     - in: not available yet — its upstream lap has produced nothing in this Run. Work without it.
> after
  node_completed after#1
  run_completed
  (completed)
"#,
    )
    .await;
    // Its break ends it at once, whatever else runs in the lap.
    plays(
        r#"
start -> lap
lap.body -> work
lap.body -> slow
work -> lap.break when {"done": {"eq": true}}
slow -> lap.break when {"done": {"eq": true}}
lap.done -> after
after -> end
node {"id": "lap", "type": "loop", "max_iter": 2, "inputs": [{"name": "in"}, {"name": "break"}], "outputs": [{"name": "body"}, {"name": "done"}]}
"#,
        r#"
> launch
  loop_iter_started {"iter":1,"loop_node_id":"lap","max_iter":2}
  node_started work#1
     - in: not available yet — its upstream lap has produced nothing in this Run. Work without it.
  node_started slow#1
     - in: not available yet — its upstream lap has produced nothing in this Run. Work without it.
> work {"done": true}
  node_completed work#1
  loop_break_received {"loop_node_id":"lap"}
  loop_done {"loop_node_id":"lap"}
  node_started after#1
     - in: not available yet — its upstream lap has produced nothing in this Run. Work without it.
> after
  node_completed after#1
  run_completed
  (completed)
"#,
    )
    .await;
    // What follows a switch reads what the switch read.
    plays(
        r#"
start -> a
a -> sw
sw.again -> fix
sw.default -> end
fix -> end
node {"id": "a", "outputs": [{"name": "out", "frontmatter": {"verdict": {"type": "string"}}}]}
node {"id": "sw", "type": "switch", "inputs": [{"name": "in"}], "outputs": [{"name": "again", "when": {"verdict": {"eq": "FAIL"}}}, {"name": "default"}]}
"#,
        r#"
> launch
  node_started a#1
> a {"verdict": "FAIL"}
  node_completed a#1
  switch_routed {"chosen_branch":"again","node_id":"sw"}
  node_started fix#1
     - in: read sw#1/again
> fix
  node_completed fix#1
  run_completed
  (completed)
"#,
    )
    .await;
    // Reached by a switch, `End` waits for the started nodes too.
    plays(
        r#"
start -> a
start -> slow
a -> sw
sw.default -> end because "nothing said"
sw.stop -> end
node {"id": "a", "outputs": [{"name": "out", "frontmatter": {"verdict": {"type": "string"}}}]}
node {"id": "sw", "type": "switch", "inputs": [{"name": "in"}], "outputs": [{"name": "stop", "when": {"verdict": {"eq": "STOP"}}}, {"name": "default"}]}
set {"wait_for_started_nodes": true}
"#,
        r#"
> launch
  node_started a#1
  node_started slow#1
> a {"verdict": "STOP"}
  node_completed a#1
  switch_routed {"chosen_branch":"stop","node_id":"sw"}
> slow
  node_completed slow#1
  run_completed
  (completed)
"#,
    )
    .await;
    // What follows the loop may be the end of the Run.
    plays(
        r#"
start -> lap
lap.body -> work
work -> lap.break when {"done": {"eq": true}}
lap.done -> end
node {"id": "lap", "type": "loop", "max_iter": 2, "inputs": [{"name": "in"}, {"name": "break"}], "outputs": [{"name": "body"}, {"name": "done"}]}
"#,
        r#"
> launch
  loop_iter_started {"iter":1,"loop_node_id":"lap","max_iter":2}
  node_started work#1
     - in: not available yet — its upstream lap has produced nothing in this Run. Work without it.
> work {"done": true}
  node_completed work#1
  loop_break_received {"loop_node_id":"lap"}
  loop_done {"loop_node_id":"lap"}
  run_completed
  (completed)
"#,
    )
    .await;
}

/// The operator settles nodes in the scheduler's place.
#[tokio::test(start_paused = true)]
async fn nodes_settled_by_the_operator() {
    plays(
        r#"
start -> gen
gen -> ok when {"verdict": {"eq": "pass"}}
gen -> other else
ok -> join
other -> late
late -> join
join -> end
"#,
        r#"
> launch
  node_started gen#1
> gen {"verdict": "no"}
  node_completed gen#1
  node_started other#1
     - in: read gen#1/out
  node_completed ok#1 {"reason":"structurally unreachable: every incoming edge to 'ok' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
> {"kind": "skip_node", "node_id": "late", "overrides": {"out": "by hand"}}
  node_completed late#1 {"override_ports":["out"],"reason":"skipped locally by operator","skipped":true,"source":"skip_node"}
  command_issued late#1 {"command":"skip_node","iter":1,"node_id":"late"}
  node_started join#1
     - in: not taken — the branch from its upstream ok was not taken in this Run. Work without it.
     - in: read late#1/out
  answered 200 {"ok":true,"skipped":true}
> other
  node_completed other#1
> {"kind": "pause_run"}
  run_paused
  (paused)
  answered 200 {"ok":true}
> join
  node_completed join#1
  (paused)
> {"kind": "resume_run"}
  run_resumed
  run_completed
  (completed)
  answered 200 ?
"#,
    )
    .await;
    // Skipped by hand, a node feeds what follows as if it had run; pruned, it feeds nothing until
    // it is launched.
    const GUARDED: &str = r#"
start -> gen
gen -> ok when {"verdict": {"eq": "pass"}}
ok -> end
"#;
    plays(
        GUARDED,
        r#"
> launch
  node_started gen#1
> gen {"verdict": "no"}
  node_completed gen#1
  run_interrupted {"reason":"unrouted: node 'gen' (iter 1) completed but conditional routing suppressed every path to End (no live branch reaches End). Candidate edges:\n  - gen.out -> ok  when verdict:   eq: pass  => not fired (read verdict=no)\nRoute it explicitly with force_route (source 'gen' -> a target), or adjust the verdict the edges read.","reason_code":"unrouted"}
  node_completed ok#1 {"reason":"structurally unreachable: every incoming edge to 'ok' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  (awaiting_user)
> tick
  (awaiting_user)
> {"kind": "start_node", "node_id": "ok"}
  command_issued {"command":"reopen_run"}
  command_issued ok {"command":"start_node","node_id":"ok","override_ports":null}
  node_started ok#2
     - in: not taken — the branch from its upstream gen was not taken in this Run. Work without it.
  answered 200 {"iter":2,"ok":true}
> ok
  node_completed ok#2
  run_completed
  (completed)
"#,
    )
    .await;
    plays(
        GUARDED,
        r#"
> launch
  node_started gen#1
> {"kind": "skip_node", "node_id": "gen"}
  node_completed gen#1 {"override_ports":[],"reason":"skipped locally by operator","skipped":true,"source":"skip_node"}
  command_issued gen#1 {"command":"skip_node","iter":1,"node_id":"gen"}
  node_completed ok#1 {"reason":"structurally unreachable: every incoming edge to 'ok' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  run_interrupted {"reason":"unrouted: 'ok' skipped because its branch was not taken, and no live branch reaches End any more. Route the Run explicitly with force_route (a completed node -> a target).","reason_code":"unrouted"}
  (awaiting_user)
  answered 200 {"ok":true,"skipped":true}
> {"kind": "skip_node", "node_id": "ok"}
  (awaiting_user)
  answered 200 {"noop":true,"ok":true,"reason":"node ok iter 1 is already completed: duplicate completion ignored"}
"#,
    )
    .await;
    // The branch not taken, run after all; then a node the operator declares done.
    plays(
        r#"
start -> gen
gen -> ok when {"verdict": {"eq": "pass"}}
gen -> end
ok -> end
"#,
        r#"
> launch
  node_started gen#1
> gen {"verdict": "no"}
  node_completed gen#1
  node_completed ok#1 {"reason":"structurally unreachable: every incoming edge to 'ok' is dead (its producing branch was not taken)","skipped":true,"source":"auto_skip_unreachable"}
  run_completed
  (completed)
> retry ok
  command_issued {"command":"reopen_run"}
  node_invalidated end, ok
  node_started ok#2
     - in: not taken — the branch from its upstream gen was not taken in this Run. Work without it.
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"invalidated":["end"],"iter":2,"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":2,"node_id":"ok"}]}
> {"kind": "mark_node_done", "node_id": "ok", "iter": 2}
  answered 409 {"error":"missing_outputs","missing":["out"],"recoverable":true}
> ok
  node_completed ok#2
  run_completed
  (completed)
"#,
    )
    .await;
}

/// A node that launched Runs ends with the last of them. One that failed holds it back until it is
/// taken up again; one that was erased does not count any more.
#[tokio::test(start_paused = true)]
async fn a_node_and_the_runs_it_launched() {
    const GRAPH: &str = "start -> boss\nboss -> after\nafter -> end";
    plays(
        GRAPH,
        r#"
> launch
  node_started boss#1
> boss launches c1
> boss launches c2
> boss
  node_awaiting_user boss#1 {"active":2,"failed":0,"reason":"children_pending"}
  (awaiting_user)
  answered 409 {"active":2,"error":"children_pending","failed":0,"message":"node `boss` is held by its child runs: 2 active — wait for them with `pdo run wait --all`, then complete again","node_id":"boss","recoverable":true}
> boss
  (awaiting_user)
  answered 409 {"active":2,"error":"children_pending","failed":0,"message":"node `boss` is held by its child runs: 2 active — wait for them with `pdo run wait --all`, then complete again","node_id":"boss","recoverable":true}
> child c1 run_completed
  (awaiting_user)
> child c2 run_failed
  (awaiting_user)
> child c2 command_issued {"command": "reopen_run"}
  (awaiting_user)
> child c2 run_completed
  node_completed boss#1 {"source":"children_settled"}
  node_started after#1
     - in: read boss#1/out
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started boss#1
> boss launches c1
> boss
  node_awaiting_user boss#1 {"active":1,"failed":0,"reason":"children_pending"}
  (awaiting_user)
  answered 409 {"active":1,"error":"children_pending","failed":0,"message":"node `boss` is held by its child runs: 1 active — wait for them with `pdo run wait --all`, then complete again","node_id":"boss","recoverable":true}
> forget c1
  node_completed boss#1 {"source":"children_settled"}
  node_started after#1
     - in: read boss#1/out
> after
  node_completed after#1
  run_completed
  (completed)
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started boss#1
> boss launches c1
> child c1 run_completed
> boss
  node_completed boss#1
  node_started after#1
     - in: read boss#1/out
"#,
    )
    .await;
    // When the Runs cannot be looked up by parent, they are all read: only its own hold a node back.
    plays(
        "start -> boss\nstart -> other\nboss -> end\nother -> end",
        r#"
> no index
> launch
  node_started boss#1
  node_started other#1
> boss launches c1
> other
  node_completed other#1
> boss
  node_awaiting_user boss#1 {"active":1,"failed":0,"reason":"children_pending"}
  (awaiting_user)
  answered 409 {"active":1,"error":"children_pending","failed":0,"message":"node `boss` is held by its child runs: 1 active — wait for them with `pdo run wait --all`, then complete again","node_id":"boss","recoverable":true}
> child c1 run_completed
  node_completed boss#1 {"source":"children_settled"}
  run_completed
  (completed)
"#,
    )
    .await;
}
