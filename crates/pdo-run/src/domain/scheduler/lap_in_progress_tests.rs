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
