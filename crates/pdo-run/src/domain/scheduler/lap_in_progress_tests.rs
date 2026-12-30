//! A join of a bounded loop waits for its feeders at EVERY lap, not at the
//! first one only, and starts when the last of them ends or can no longer run
//! in the lap.

use super::convergence_tests::node;
use super::lap_play_tests::{play, Play, NOTHING, TRIANGLE};
use crate::domain::state::NodeStatus;

#[test]
fn at_every_lap_a_join_waits_for_the_feeder_that_runs_between_it_and_the_entry() {
    let mut p = play(&TRIANGLE, &["a", "b", "c"], 3, &[]);
    for lap in 1..=3 {
        assert_eq!(p.done("a", "x"), [format!("b{lap}")]);
        assert_eq!(p.done("b", "x"), [format!("c{lap}")]);
        if lap < 3 {
            assert_eq!(p.done("c", "FAIL"), [format!("a{}", lap + 1)]);
        }
    }
    assert_eq!(p.done("c", "PASS"), ["END"]);
}

#[test]
fn a_join_waits_for_the_longer_branch_even_when_the_shorter_ends_first() {
    let edges = [
        ("start", "build", ""),
        ("build", "test", ""),
        ("build", "lint", ""),
        ("lint", "sum", ""),
        ("test", "check", ""),
        ("sum", "check", ""),
        ("check", "build", "FAIL"),
        ("check", "end", "PASS"),
    ];
    let mut p = play(&edges, &["build", "test", "lint", "sum", "check"], 3, &[]);
    for lap in 1..=2 {
        let both = [format!("test{lap}"), format!("lint{lap}")];
        assert_eq!(p.done("build", "x"), both);
        assert_eq!(p.done("test", "x"), NOTHING);
        assert_eq!(p.done("lint", "x"), [format!("sum{lap}")]);
        assert_eq!(p.done("sum", "x"), [format!("check{lap}")]);
        p.done("check", "FAIL");
    }
}

/// `u` feeds `t` on GO only; the join `c` is fed by `b` and `t`.
const OPTIONAL_BRANCH: [(&str, &str, &str); 8] = [
    ("start", "a", ""),
    ("a", "b", ""),
    ("a", "u", ""),
    ("u", "t", "GO"),
    ("t", "c", ""),
    ("b", "c", ""),
    ("c", "a", "FAIL"),
    ("c", "end", "PASS"),
];

fn optional_branch_at_lap_2() -> Play {
    let mut p = play(&OPTIONAL_BRANCH, &["a", "b", "u", "t", "c"], 3, &[]);
    p.all_done(&["a", "b"]);
    p.done("u", "GO");
    assert_eq!(p.done("t", "x"), ["c1"]);
    p.done("c", "FAIL");
    p.done("a", "x");
    p
}

#[test]
fn a_branch_not_taken_at_lap_2_releases_the_join_whichever_ends_last() {
    let mut p = optional_branch_at_lap_2();
    assert_eq!(p.done("b", "x"), NOTHING, "u may still take t");
    assert_eq!(p.done("u", "NO"), ["c2"]);

    let mut p = optional_branch_at_lap_2();
    assert_eq!(p.done("u", "NO"), NOTHING);
    assert_eq!(p.done("b", "x"), ["c2"]);
}

/// `c` alone decides the lap; `slow` and `b` feed the join `j`.
const STRAGGLER: [(&str, &str, &str); 9] = [
    ("start", "a", ""),
    ("a", "c", ""),
    ("a", "b", ""),
    ("a", "slow", ""),
    ("b", "j", ""),
    ("slow", "j", ""),
    ("j", "a", "AGAIN"),
    ("c", "a", "FAIL"),
    ("c", "end", "PASS"),
];

#[test]
fn a_member_still_at_work_when_the_loop_moved_on_runs_the_lap_in_progress() {
    let mut p = play(&STRAGGLER, &["a", "b", "c", "slow", "j"], 5, &[]);
    p.all_done(&["a", "b"]);
    p.done("c", "FAIL");
    assert_eq!(p.done("a", "x"), ["c2", "b2"], "slow is on lap 1");
    assert_eq!(p.done("b", "x"), NOTHING, "the join waits for slow");
    assert_eq!(p.done("slow", "x"), ["slow2"], "and never runs lap 1");
    assert_eq!(p.done("slow", "x"), ["j2"]);
}

#[test]
fn a_join_never_waits_for_the_exclusive_branch_not_taken() {
    let edges = [
        ("start", "a", ""),
        ("a", "b", "B"),
        ("a", "c", "C"),
        ("b", "c", ""),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
    ];
    let mut p = play(&edges, &["a", "b", "c"], 4, &[]);
    assert_eq!(p.done("a", "B"), ["b1"]);
    assert_eq!(p.done("b", "x"), ["c1"]);
    p.done("c", "FAIL");
    assert_eq!(p.done("a", "C"), ["c2"]);
    p.done("c", "FAIL");
    assert_eq!(p.done("a", "B"), ["b3"]);
    assert_eq!(p.done("b", "x"), ["c3"]);
}

/// `b -> c -> b` inside the loop: `c` comes after `b` in the lap, `b` does not
/// wait for it.
#[test]
fn a_member_never_waits_for_one_that_runs_after_it_in_the_lap() {
    let edges = [
        ("start", "a", ""),
        ("a", "b", ""),
        ("b", "c", ""),
        ("c", "b", "REDO"),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
    ];
    let mut p = play(&edges, &["a", "b", "c"], 3, &[]);
    for lap in 1..=2 {
        assert_eq!(p.done("a", "x"), [format!("b{lap}")]);
        assert_eq!(p.done("b", "x"), [format!("c{lap}")]);
        p.done("c", "FAIL");
    }
}

#[test]
fn an_on_demand_member_that_ran_at_lap_1_holds_nobody_at_lap_2() {
    let mut edges = TRIANGLE.to_vec();
    edges.extend([("a", "d", ""), ("d", "c", "")]);
    let mut p = play(&edges, &["a", "b", "c", "d"], 3, &["d"]);
    p.done("a", "x");
    p.start("d", 1);
    p.done("d", "x");
    assert_eq!(p.done("b", "x"), ["c1"]);
    p.done("c", "FAIL");
    assert_eq!(p.done("a", "x"), ["b2"]);
    assert_eq!(p.done("b", "x"), ["c2"]);
}

/// `y`, outside the loop, feeds `b` on GO only: `c` waits for `b` until `y` says
/// it will not come, whoever else is at work in the loop.
#[test]
fn a_node_outside_the_loop_that_does_not_feed_a_member_releases_its_join() {
    let edges = [
        ("start", "a", ""),
        ("start", "y", ""),
        ("a", "b", "GO"),
        ("y", "b", "GO"),
        ("a", "slow", ""),
        ("a", "c", ""),
        ("b", "c", ""),
        ("slow", "a", "FAIL"),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
    ];
    let members = ["a", "b", "c", "slow"];
    let mut p = play(&edges, &members, 3, &[]);
    assert_eq!(p.done("a", "x"), ["slow1"], "y may still start b");
    assert_eq!(p.done("y", "NO"), ["c1"]);

    // Nobody else at work: `b` is pruned, and that releases `c`.
    let mut p = play(&edges, &members, 3, &[]);
    p.all_done(&["a", "slow"]);
    assert_eq!(p.done("y", "NO"), ["c1"]);
}

/// The same two nodes away: `w`, between `y` and `b`, is pruned, then `b`, and
/// the join held for them does not keep them alive.
#[test]
fn a_branch_pruned_outside_the_loop_releases_the_join_it_led_to() {
    let edges = [
        ("start", "a", ""),
        ("start", "y", ""),
        ("y", "w", "GO"),
        ("w", "b", ""),
        ("a", "b", "GO"),
        ("a", "c", ""),
        ("b", "c", ""),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
    ];
    let mut p = play(&edges, &["a", "b", "c"], 3, &[]);
    assert_eq!(p.done("a", "x"), NOTHING, "w may still start b");
    assert_eq!(p.done("y", "NO"), ["c1"]);
}

/// `t` waited at lap 1 for `y`, outside the loop. `y` ends at lap 2 while `v`
/// can still come: once it cannot, `t` first runs, at the lap in progress.
#[test]
fn a_member_released_by_a_node_outside_the_loop_runs_the_lap_in_progress() {
    let edges = [
        ("start", "a", ""),
        ("start", "y", ""),
        ("a", "c", ""),
        ("a", "u", ""),
        ("u", "v", "GO"),
        ("v", "t", "OK"),
        ("y", "t", "OK"),
        ("t", "a", "AGAIN"),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
    ];
    let mut p = play(&edges, &["a", "c", "u", "v", "t"], 3, &[]);
    p.done("a", "x");
    p.done("u", "GO");
    assert_eq!(p.done("v", "OK"), NOTHING, "y is at work");
    p.done("c", "FAIL");
    p.done("a", "x");
    assert_eq!(p.done("y", "OK"), NOTHING, "u may still take v");
    assert_eq!(p.done("u", "NO"), ["t2"]);
}

/// `d` never runs again a node already launched: `t`, which ran lap 1, will not
/// run lap 2 on its behalf, and `c` does not wait for it.
#[test]
fn an_on_demand_member_at_work_holds_no_join_through_a_member_it_cannot_run_again() {
    let mut edges = TRIANGLE.to_vec();
    edges.extend([
        ("a", "t", "GO"),
        ("a", "d", ""),
        ("d", "t", ""),
        ("t", "c", ""),
    ]);
    let mut p = play(&edges, &["a", "b", "c", "t", "d"], 3, &["d"]);
    assert_eq!(p.done("a", "GO"), ["b1", "t1"]);
    p.all_done(&["b", "t"]);
    p.done("c", "FAIL");
    p.start("d", 1);
    assert_eq!(p.done("a", "x"), ["b2"]);
    assert_eq!(p.done("b", "x"), ["c2"]);
}

/// `s` ends lap 1 late and lap 2 does not lead to `j`: nobody else will run it,
/// so it runs the lap its feeders ran, whichever of `s` and `a` ends last.
#[test]
fn a_join_the_lap_in_progress_no_longer_leads_to_runs_the_one_its_feeders_ran() {
    let edges = [
        ("start", "a", ""),
        ("a", "c", ""),
        ("a", "b", "GO"),
        ("a", "s", "GO"),
        ("b", "j", "OK"),
        ("s", "j", "OK"),
        ("j", "a", "AGAIN"),
        ("j", "end", ""),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
    ];
    for s_first in [true, false] {
        let mut p = play(&edges, &["a", "b", "s", "j", "c"], 3, &[]);
        p.done("a", "GO");
        p.done("b", "OK");
        assert_eq!(p.done("c", "FAIL"), ["a2"]);
        if s_first {
            assert_eq!(p.done("s", "OK"), NOTHING, "a may still take b and s");
            assert_eq!(p.done("a", "NO"), ["c2", "j1"]);
        } else {
            assert_eq!(p.done("a", "NO"), ["c2"]);
            assert_eq!(p.done("s", "OK"), ["j1"]);
        }
        assert_eq!(p.done("c", "PASS"), NOTHING);
        assert_eq!(p.done("j", "x"), ["END"]);
    }
}

/// `b` ended at lap 1, `s` at lap 2, and lap 3 leads to neither: the join runs
/// once, at the latest of the two.
#[test]
fn a_join_whose_feeders_ended_on_several_laps_runs_the_latest() {
    let edges = [
        ("start", "a", ""),
        ("a", "b", "GO"),
        ("a", "u", ""),
        ("a", "c", ""),
        ("u", "s", "GO"),
        ("b", "j", "OK"),
        ("s", "j", "OK"),
        ("j", "a", "AGAIN"),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
    ];
    let mut p = play(&edges, &["a", "b", "u", "s", "j", "c"], 4, &[]);
    p.done("a", "GO");
    p.done("b", "OK");
    p.done("c", "FAIL");
    p.done("a", "x");
    assert_eq!(p.done("u", "GO"), ["s1", "u2"]);
    p.done("s", "OK");
    assert_eq!(p.done("u", "GO"), ["s2"]);
    p.done("c", "FAIL");
    p.done("a", "x");
    assert_eq!(p.done("s", "OK"), NOTHING, "u may still take s at lap 3");
    assert_eq!(p.done("u", "NO"), ["j2"]);
}

/// `b -> c -> b` inside the loop, `a` feeding both: `c` waits for `b`, which
/// only a conditional edge leads back to.
#[test]
fn a_join_waits_for_a_feeder_it_may_send_back_to_work() {
    let mut edges = TRIANGLE.to_vec();
    edges.push(("c", "b", "REDO"));
    let mut p = play(&edges, &["a", "b", "c"], 3, &[]);
    for lap in 1..=2 {
        assert_eq!(p.done("a", "x"), [format!("b{lap}")]);
        assert_eq!(p.done("b", "x"), [format!("c{lap}")]);
        p.done("c", "FAIL");
    }

    // At a lap that does not take `b`, `c` would wait for itself.
    let mut edges = edges.clone();
    edges[1] = ("a", "b", "GO");
    let mut p = play(&edges, &["a", "b", "c"], 3, &[]);
    assert_eq!(p.done("a", "GO"), ["b1"]);
    assert_eq!(p.done("b", "x"), ["c1"]);
    p.done("c", "FAIL");
    assert_eq!(p.done("a", "NO"), ["c2"]);
}

/// Only `d` can still send the Run to `b`, and `d` waits for `c`: `c` does not
/// wait for `b`, or neither would start.
#[test]
fn a_join_never_waits_for_a_feeder_that_only_comes_after_it() {
    let edges = [
        ("start", "a", ""),
        ("start", "y", ""),
        ("y", "c", ""),
        ("a", "b", "GO"),
        ("b", "c", ""),
        ("c", "d", ""),
        ("a", "d", ""),
        ("d", "b", "REDO"),
        ("d", "a", "FAIL"),
        ("d", "end", "PASS"),
    ];
    let mut p = play(&edges, &["a", "b", "c", "d"], 2, &[]);
    assert_eq!(p.done("y", "x"), NOTHING, "a may still take b");
    assert_eq!(p.done("a", "NO"), ["c1"]);
    assert_eq!(p.done("c", "x"), ["d1"]);
}

/// Who closes the lap is not the join: the Run is not parked `unrouted` while
/// the join still has to run it.
#[test]
fn a_run_whose_join_still_has_to_run_the_lap_is_not_parked() {
    let edges = [
        ("start", "a", ""),
        ("a", "b", ""),
        ("a", "u", ""),
        ("u", "t", "GO"),
        ("t", "c", ""),
        ("b", "c", ""),
        ("c", "end", "PASS"),
        ("c", "d", "FAIL"),
        ("d", "a", "AGAIN"),
    ];
    let mut p = play(&edges, &["a", "b", "u", "t", "c", "d"], 3, &[]);
    p.all_done(&["a", "b"]);
    p.done("u", "GO");
    p.done("t", "x");
    p.done("c", "FAIL");
    assert_eq!(p.done("d", "AGAIN"), ["a2"]);
    p.all_done(&["a", "b"]);
    assert_eq!(p.done("u", "NO"), ["c2"]);
    assert_eq!(p.done("c", "PASS"), ["END"]);
}

/// A member that skipped lap 1 is ready for the sweep off its feeder's lap 2.
#[test]
fn the_sweep_starts_a_member_that_never_ran_at_the_lap_of_its_feeder() {
    let mut p = play(&TRIANGLE, &["a", "b", "c"], 3, &[]);
    for id in ["a", "b"] {
        let laps = [(1, NodeStatus::Completed), (2, NodeStatus::Completed)];
        p.run.nodes.insert(id.into(), node(id, &laps));
    }
    p.run.loop_states.get_mut("l").unwrap().current_iter = 2;
    p.log.clear();
    p.sweep();
    assert_eq!(p.log, ["c2"]);
}
