//! A node after a bounded loop waits for the members that feed it to run the
//! last lap, unless they no longer can.

use super::convergence_tests::node;
use super::lap_play_tests::{play, Play, NOTHING, TRIANGLE};
use super::{end_is_dead, refused_loop_at_rest};
use crate::domain::state::{LoopCost, NodeStatus};

/// `ship`, after the loop, is fed by the gate `c` on PASS and by `b`, behind `s`.
fn ship_after_the_loop(into_b: &'static str) -> Play {
    let edges = [
        ("start", "a", ""),
        ("a", "c", ""),
        ("a", "s", ""),
        ("s", "b", into_b),
        ("b", "ship", ""),
        ("b", "a", "AGAIN"),
        ("c", "ship", "PASS"),
        ("c", "a", "FAIL"),
        ("ship", "end", ""),
    ];
    let mut p = play(&edges, &["a", "b", "c", "s"], 3, &[]);
    p.done("a", "x");
    p.done("s", "GO");
    p.done("b", "x");
    assert_eq!(p.done("c", "FAIL"), ["a2"]);
    p.done("a", "x");
    assert_eq!(p.done("c", "PASS"), NOTHING, "b may still run lap 2");
    p
}

#[test]
fn a_node_after_the_loop_waits_for_its_feeder_to_run_the_last_lap() {
    let mut p = ship_after_the_loop("");
    assert_eq!(p.done("s", "x"), ["b2"]);
    assert_eq!(p.done("b", "x"), ["ship1"]);
    assert_eq!(p.done("ship", "x"), ["END"]);
}

#[test]
fn a_node_after_the_loop_starts_when_the_branch_it_waited_for_dies() {
    assert_eq!(ship_after_the_loop("GO").done("s", "NO"), ["ship1"]);
}

/// The feeder ends lap 1 late, the gate said PASS at lap 2: it runs lap 2 first.
#[test]
fn a_node_after_the_loop_does_not_start_on_a_feeder_late_by_a_lap() {
    let edges = [
        ("start", "a", ""),
        ("a", "c", ""),
        ("a", "b", ""),
        ("b", "ship", ""),
        ("b", "a", "AGAIN"),
        ("c", "ship", "PASS"),
        ("c", "a", "FAIL"),
        ("ship", "end", ""),
    ];
    let mut p = play(&edges, &["a", "b", "c"], 3, &[]);
    p.done("a", "x");
    p.done("c", "FAIL");
    p.done("a", "x");
    assert_eq!(p.done("c", "PASS"), NOTHING);
    assert_eq!(p.done("b", "x"), ["b2"]);
    assert_eq!(p.done("b", "x"), ["ship1"]);
}

/// `b` ends lap 1 late, and lap 2 does not take it: its work of lap 1 is its
/// last, `ship` starts on it.
#[test]
fn a_node_after_the_loop_starts_on_the_last_lap_its_feeder_ran() {
    let edges = [
        ("start", "a", ""),
        ("a", "c", ""),
        ("a", "b", "GO"),
        ("b", "ship", "OK"),
        ("b", "a", "AGAIN"),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
        ("ship", "end", ""),
    ];
    let mut p = play(&edges, &["a", "b", "c"], 3, &[]);
    p.done("a", "GO");
    p.done("c", "FAIL");
    assert_eq!(p.done("b", "OK"), NOTHING, "a may still take b at lap 2");
    assert_eq!(p.done("a", "NO"), ["c2", "ship1"]);
}

/// `ship` also waits for `y`, outside the loop: `y` ended while `b` could still
/// come, and it is `y`'s edge that starts `ship` once `b` cannot.
#[test]
fn a_branch_that_dies_releases_a_node_fed_from_outside_the_loop() {
    let edges = [
        ("start", "a", ""),
        ("start", "y", ""),
        ("a", "c", ""),
        ("a", "s", ""),
        ("s", "b", "GO"),
        ("b", "ship", "OK"),
        ("b", "a", "AGAIN"),
        ("y", "ship", "OK"),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
        ("ship", "end", ""),
    ];
    let mut p = play(&edges, &["a", "b", "c", "s"], 3, &[]);
    p.done("a", "x");
    p.done("s", "GO");
    p.done("b", "OK");
    p.done("c", "FAIL");
    p.done("a", "x");
    p.done("c", "PASS");
    assert_eq!(p.done("y", "OK"), NOTHING, "b may still run lap 2");
    assert_eq!(p.done("s", "NO"), ["ship1"]);
}

/// The last lap leaves by an exit read off the member that closes it: the node
/// it leads to starts all the same when it had to wait.
#[test]
fn an_exhausted_loop_s_exit_starts_once_the_branch_it_waited_for_dies() {
    let edges = [
        ("start", "a", ""),
        ("a", "c", ""),
        ("a", "s", ""),
        ("s", "b", "GO"),
        ("b", "ship", "OK"),
        ("b", "a", "AGAIN"),
        ("a", "ship", "FAIL"),
        ("c", "a", "FAIL"),
        ("ship", "end", ""),
    ];
    let mut p = play(&edges, &["a", "b", "c", "s"], 2, &[]);
    p.done("a", "x");
    p.done("s", "GO");
    p.done("b", "x");
    p.done("c", "FAIL");
    p.done("a", "x");
    assert_eq!(p.done("c", "FAIL"), NOTHING, "exhausted, b may still run");
    assert_eq!(p.done("s", "NO"), ["ship1"]);
}

/// Nothing leads from `s` or `b` back to the entry: they run at lap 1 only.
#[test]
fn a_member_with_no_way_back_to_the_entry_holds_nobody_at_a_later_lap() {
    let edges = [
        ("start", "a", ""),
        ("a", "c", ""),
        ("a", "s", ""),
        ("s", "b", ""),
        ("b", "ship", ""),
        ("c", "ship", "PASS"),
        ("c", "a", "FAIL"),
        ("ship", "end", ""),
    ];
    let mut p = play(&edges, &["a", "b", "c", "s"], 3, &[]);
    p.all_done(&["a", "s", "b"]);
    p.done("c", "FAIL");
    assert_eq!(p.done("a", "x"), ["c2"]);
    assert_eq!(p.done("c", "PASS"), ["ship1"]);
}

/// The loop's branch was not taken: its entry, pruned, will never come, and
/// neither will `b`. `ship` starts on the other branch.
#[test]
fn a_loop_never_entered_holds_nobody() {
    let edges = [
        ("start", "x", ""),
        ("x", "a", "LOOP"),
        ("x", "y", "SKIP"),
        ("a", "b", ""),
        ("b", "a", "FAIL"),
        ("b", "ship", "PASS"),
        ("y", "ship", ""),
        ("ship", "end", ""),
    ];
    let mut p = play(&edges, &["a", "b"], 3, &[]);
    for id in ["a", "b"] {
        let mut skipped = node(id, &[(1, NodeStatus::Skipped)]);
        skipped.pruned = true;
        p.run.nodes.insert(id.into(), skipped);
    }
    p.done("x", "SKIP");
    assert_eq!(p.done("y", "x"), ["ship1"]);
}

/// The bound lowered under the lap in progress: that lap goes to its end, so its
/// members still hold what follows the loop. No other lap starts.
#[test]
fn a_lap_past_the_lowered_bound_goes_to_its_end_and_is_waited_for() {
    let mut edges = TRIANGLE.to_vec();
    edges.extend([
        ("start", "y", ""),
        ("y", "ship", "OK"),
        ("b", "ship", ""),
        ("ship", "end", ""),
    ]);
    let mut p = play(&edges, &["a", "b", "c"], 3, &[]);
    p.all_done(&["a", "b"]);
    assert_eq!(p.done("c", "FAIL"), ["a2"]);
    p.run.region_max_iter_overrides.insert("l".into(), 1);
    assert_eq!(p.done("a", "x"), ["b2"]);
    assert_eq!(p.done("y", "OK"), NOTHING, "b runs lap 2");
    assert_eq!(p.done("b", "x"), ["c2", "ship1"]);
    p.done("c", "FAIL");
    assert!(!p.log.contains(&"a3".to_string()), "{:?}", p.log);
}

/// The readiness sweep alone, between a completion in the log and its routing.
#[test]
fn the_sweep_holds_a_node_after_the_loop_until_its_feeder_ran_the_lap() {
    let edges = [
        ("start", "a", ""),
        ("start", "y", ""),
        ("a", "b", ""),
        ("b", "c", ""),
        ("b", "ship", ""),
        ("y", "ship", ""),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
        ("ship", "end", ""),
    ];
    let mut p = play(&edges, &["a", "b", "c"], 3, &[]);
    p.all_done(&["a", "b"]);
    assert_eq!(p.done("c", "FAIL"), ["a2"]);
    p.settle("y", "x");
    p.log.clear();
    p.sweep();
    assert_eq!(p.log, NOTHING, "b ran lap 1 and is due at lap 2");
    assert_eq!(p.done("a", "x"), ["b2"]);
    assert_eq!(p.done("b", "x"), ["c2", "ship1"]);
}

/// `c` leads to `End` on PASS, `d` (run when `a` says GO) asks for another lap on
/// FAIL. Both are at work on lap 1.
fn one_exits_one_loops(max_iter: i64) -> Play {
    let edges = [
        ("start", "a", ""),
        ("a", "c", ""),
        ("a", "d", "GO"),
        ("c", "end", "PASS"),
        ("c", "a", "REDO"),
        ("d", "a", "FAIL"),
    ];
    let mut p = play(&edges, &["a", "c", "d"], max_iter, &[]);
    assert_eq!(p.done("a", "GO"), ["c1", "d1"]);
    p
}

fn end_dead(p: &Play) -> bool {
    end_is_dead(&p.pipeline, &p.run, &p.fields, &p.vars)
}

/// `d` ended and its edge back is not routed yet: the next lap may still lead
/// `c` to `End`.
#[test]
fn a_lap_another_member_asked_for_keeps_end_alive() {
    let mut p = one_exits_one_loops(3);
    p.settle("c", "FAIL");
    p.settle("d", "FAIL");
    assert!(!end_dead(&p));
}

#[test]
fn a_lap_asked_for_past_the_bound_does_not_keep_end_alive() {
    let mut p = one_exits_one_loops(1);
    p.settle("c", "FAIL");
    p.settle("d", "FAIL");
    assert!(end_dead(&p));
}

/// `d` asked for lap 2, which did not take it: its edge back says nothing of lap 3.
#[test]
fn a_lap_already_taken_does_not_keep_end_alive() {
    let mut p = one_exits_one_loops(3);
    p.settle("c", "FAIL");
    assert_eq!(p.done("d", "FAIL"), ["a2"]);
    assert_eq!(p.done("a", "NO"), ["c2"]);
    p.settle("c", "FAIL");
    assert!(end_dead(&p));
}

/// The cost cap refuses the lap `d` asks for, and the edge of `c` into `j` is not
/// routed yet: `j`, which ran lap 1, is still to run lap 2, and may lead to `End`.
#[test]
fn a_member_still_to_start_comes_before_the_wait_of_a_loop_the_cap_stops() {
    let edges = [
        ("start", "a", ""),
        ("a", "c", ""),
        ("a", "d", ""),
        ("c", "j", "GO"),
        ("j", "a", "REDO"),
        ("j", "end", "PASS"),
        ("d", "a", "FAIL"),
    ];
    let mut p = play(&edges, &["a", "c", "d", "j"], 5, &[]);
    p.done("a", "x");
    p.done("d", "x");
    assert_eq!(p.done("c", "GO"), ["j1"]);
    assert_eq!(p.done("j", "REDO"), ["a2"]);
    assert_eq!(p.done("a", "x"), ["c2", "d2"]);
    let spent = LoopCost {
        usd: Some(4.0),
        estimated: false,
        partial: false,
        unpriced_models: Vec::new(),
        unavailable_reasons: Vec::new(),
        executions: 0,
        readable_executions: 0,
        members: Vec::new(),
        cap_usd: None,
    };
    p.run.loop_costs.insert("l".into(), spent);
    p.run
        .region_max_cost_overrides
        .insert("l".into(), Some(3.0));
    let wait = |p: &Play| refused_loop_at_rest(&p.pipeline, &p.run, &p.fields, &p.vars);
    p.settle("d", "FAIL");
    p.settle("c", "GO");
    assert_eq!(wait(&p), None);
    p.start("j", 2);
    p.settle("j", "x");
    assert!(wait(&p).is_some());
}
