//! A required input that cannot arrive skips its node, at the lap where that
//! happens (CORE-750): the « Should be » column of the tables of CORE-646, one
//! test per row, whatever the order of the nodes in the pipeline.
//!
//! `p` picks: `GO` takes the branch of `must`, through `s`. `o` always feeds
//! `opt`. `b` builds, `c` checks and closes the lap.

use super::lap_play_tests::{play, Play, NOTHING};

type Edge = (&'static str, &'static str, &'static str);

const LOOP: [Edge; 9] = [
    ("start", "p", ""),
    ("p", "s", "GO"),
    ("p", "o", ""),
    ("s", "b.must!", ""),
    ("o", "b.opt", ""),
    ("b", "c", ""),
    ("o", "c", ""),
    ("c", "p", "FAIL"),
    ("c", "end", "PASS"),
];
const MEMBERS: [&str; 5] = ["p", "s", "o", "b", "c"];

/// Plays `scenario` on the loop, its nodes declared in both orders.
fn each_order(edges: &[Edge], members: &[&str], scenario: impl Fn(&mut Play)) {
    let mut reversed = edges.to_vec();
    reversed.reverse();
    for edges in [edges.to_vec(), reversed] {
        scenario(&mut play(&edges, members, 3, &[]));
    }
}

/// `p` ends the lap with `verdict`, then `rest` end in turn: all that started.
fn lap(play: &mut Play, verdict: &str, rest: &[(&str, &str)]) -> Vec<String> {
    let mut started = play.done("p", verdict);
    for (id, verdict) in rest {
        started.extend(play.done(id, verdict));
    }
    started.sort();
    started
}

// Outside a loop.

const NO_LOOP: [Edge; 5] = [
    ("start", "p", ""),
    ("p", "b.must!", "GO"),
    ("p", "b.opt", ""),
    ("b", "z", ""),
    ("z", "end", ""),
];

#[test]
fn one_answer_closes_must_and_feeds_opt() {
    each_order(&NO_LOOP, &[], |play| {
        assert_eq!(play.done("p", "NO"), ["PARK:unrouted"]);
        play.skipped.sort();
        assert_eq!(play.skipped, ["b1", "z1"]);
    });
}

#[test]
fn another_node_feeds_opt_before_or_after() {
    let edges = [
        ("start", "p", ""),
        ("start", "o", ""),
        ("p", "b.must!", "GO"),
        ("o", "b.opt", ""),
        ("b", "z", ""),
        ("z", "end", ""),
    ];
    for [first, last] in [["p", "o"], ["o", "p"]] {
        each_order(&edges, &[], |play| {
            let mut log = play.done(first, "NO");
            log.extend(play.done(last, "NO"));
            assert!(!log.contains(&"b1".to_string()), "{log:?}");
            play.skipped.sort();
            assert_eq!(play.skipped, ["b1", "z1"]);
        });
    }
    each_order(&edges, &[], |play| {
        assert_eq!(play.done("o", "x"), NOTHING);
        assert_eq!(play.done("p", "GO"), ["b1"]);
        assert_eq!(play.skipped, NOTHING);
    });
}

/// The edge of `must` carries two outputs: `b` reads each under its own name, and
/// requires the second.
#[test]
fn an_edge_that_carries_several_outputs_closes_each_input_it_brings() {
    for (verdict, starts) in [("NO", false), ("GO", true)] {
        each_order(&NO_LOOP, &[], |play| {
            for b in play.pipeline.nodes.iter_mut().filter(|n| n.id == "b") {
                let must = b.inputs.iter_mut().find(|p| p.required);
                must.unwrap().name = "plan".into();
            }
            let mut edges = play.pipeline.edges.iter_mut();
            let edge = edges.find(|e| e.target.port == "must").unwrap();
            edge.source.ports = vec!["out".into(), "plan".into()];

            let log = play.done("p", verdict);
            assert_eq!(log.contains(&"b1".to_string()), starts, "{log:?}");
            let skipped = play.skipped.contains(&"b1".to_string());
            assert_eq!(skipped, !starts, "{:?}", play.skipped);
        });
    }
}

// In a loop.

#[test]
fn closed_at_lap_1_then_arrived_at_lap_2() {
    each_order(&LOOP, &MEMBERS, |play| {
        assert_eq!(lap(play, "NO", &[("o", "x")]), ["c1", "o1"]);
        assert_eq!(play.skipped, ["b1"]);
        assert_eq!(play.done("c", "FAIL"), ["p2"]);
        let started = lap(play, "GO", &[("o", "x"), ("s", "x"), ("b", "x")]);
        assert_eq!(started, ["b2", "c2", "o2", "s2"]);
        assert_eq!(play.done("c", "PASS"), ["END"]);
    });
}

#[test]
fn arrived_at_lap_1_then_closed_at_lap_2() {
    each_order(&LOOP, &MEMBERS, |play| {
        lap(play, "GO", &[("s", "x"), ("o", "x"), ("b", "x")]);
        assert_eq!(play.done("c", "FAIL"), ["p2"]);
        assert_eq!(lap(play, "NO", &[("o", "x")]), ["c2", "o2"]);
        assert_eq!(play.skipped, ["b2"], "the file of lap 1 does not count");
        assert_eq!(play.run.latest_completed_iter("b"), Some(1));
        assert_eq!(play.done("c", "PASS"), ["END"]);
    });
}

#[test]
fn closed_at_both_laps() {
    each_order(&LOOP, &MEMBERS, |play| {
        lap(play, "NO", &[("o", "x"), ("c", "FAIL")]);
        assert_eq!(lap(play, "NO", &[("o", "x")]), ["c2", "o2"]);
        assert_eq!(play.skipped, ["b1", "b2"]);
    });
}

#[test]
fn closed_at_both_laps_as_the_only_input() {
    let edges: Vec<Edge> = LOOP.into_iter().filter(|e| e.1 != "b.opt").collect();
    each_order(&edges, &MEMBERS, |play| {
        lap(play, "NO", &[("o", "x"), ("c", "FAIL")]);
        lap(play, "NO", &[("o", "x")]);
        assert_eq!(play.skipped, ["b1", "b2"]);
        assert_eq!(play.at_work(), ["c"]);
    });
}

#[test]
fn still_on_its_way_at_lap_2_and_slower_than_opt() {
    each_order(&LOOP, &MEMBERS, |play| {
        lap(play, "GO", &[("s", "x"), ("o", "x"), ("b", "x")]);
        play.done("c", "FAIL");
        assert_eq!(lap(play, "GO", &[("o", "x")]), ["o2", "s2"]);
        assert_eq!(play.done("s", "x"), ["b2"]);
        assert_eq!(play.done("b", "x"), ["c2"]);
        assert_eq!(play.skipped, NOTHING);
    });
}

/// `y`, outside the loop, ends once the loop is at lap 2: `b` runs that lap.
#[test]
fn an_input_from_outside_that_ends_last_starts_the_lap_in_progress() {
    let edges = [
        ("start", "p", ""),
        ("start", "y", ""),
        ("p", "b.must!", "GO"),
        ("y", "b.opt", ""),
        ("p", "c", ""),
        ("b", "c", ""),
        ("c", "p", "FAIL"),
        ("c", "end", "PASS"),
    ];
    each_order(&edges, &["p", "b", "c"], |play| {
        lap(play, "NO", &[("c", "FAIL")]);
        assert_eq!(play.skipped, ["b1"]);
        assert_eq!(play.done("p", "GO"), NOTHING);
        assert_eq!(play.done("y", "x"), ["b2"]);
        assert_eq!(play.done("b", "x"), ["c2"]);
    });
}

#[test]
fn from_a_node_before_the_loop() {
    let mut edges = vec![("start", "x", ""), ("x", "p", ""), ("x", "b.must!", "")];
    edges.extend([("p", "o", ""), ("o", "b.opt", ""), ("b", "c", "")]);
    edges.extend([("c", "p", "FAIL"), ("c", "end", "PASS")]);
    each_order(&edges, &["p", "o", "b", "c"], |play| {
        play.done("x", "x");
        for (n, verdict) in [(1, "FAIL"), (2, "PASS")] {
            let started = lap(play, "x", &[("o", "x"), ("b", "x")]);
            assert_eq!(started, [format!("b{n}"), format!("c{n}"), format!("o{n}")]);
            play.done("c", verdict);
        }
        assert_eq!(play.log, ["END"]);
        assert_eq!(play.skipped, NOTHING);
    });
}

/// `b` alone sends the loop round, or out of it.
#[test]
fn the_node_that_holds_the_exit_closed() {
    let edges = [
        ("start", "p", ""),
        ("p", "b.must!", "GO"),
        ("p", "b.opt", ""),
        ("b", "p", "FAIL"),
        ("b", "end", "PASS"),
    ];
    each_order(&edges, &["p", "b"], |play| {
        assert_eq!(play.done("p", "NO"), ["PARK:unrouted"]);
        assert_eq!(play.skipped, ["b1"]);
    });
    each_order(&edges, &["p", "b"], |play| {
        lap(play, "GO", &[("b", "FAIL")]);
        assert_eq!(play.done("p", "NO"), ["PARK:unrouted"]);
        assert_eq!(play.skipped, ["b2"]);
    });
}

/// `z`, after the loop, requires `b`.
fn with_a_node_after() -> Vec<Edge> {
    let mut edges: Vec<Edge> = LOOP.into_iter().filter(|e| e.1 != "end").collect();
    edges.extend([("b", "z.r!", ""), ("c", "z.ok", "PASS"), ("z", "end", "")]);
    edges
}

#[test]
fn a_node_after_the_loop_requires_one_that_never_ran() {
    each_order(&with_a_node_after(), &MEMBERS, |play| {
        lap(play, "NO", &[("o", "x")]);
        assert_eq!(play.skipped, ["b1"], "the loop may go round again");
        assert_eq!(play.done("c", "PASS"), ["PARK:unrouted"]);
        play.skipped.sort();
        assert_eq!(play.skipped, ["b1", "s1", "z1"]);
    });
}

#[test]
fn a_node_after_the_loop_reads_the_last_lap_completed() {
    each_order(&with_a_node_after(), &MEMBERS, |play| {
        lap(play, "GO", &[("s", "x"), ("o", "x"), ("b", "x")]);
        play.done("c", "FAIL");
        lap(play, "NO", &[("o", "x")]);
        assert_eq!(play.skipped, ["b2"]);
        assert_eq!(play.done("c", "PASS"), ["z1"]);
        assert_eq!(play.done("z", "x"), ["END"]);
    });
}

/// The loop runs out of laps: its exit from `b`, which never ran, brings nothing.
#[test]
fn an_exhausted_loop_does_not_start_a_node_that_requires_one_that_never_ran() {
    each_order(&with_a_node_after(), &MEMBERS, |play| {
        for _ in 0..2 {
            lap(play, "NO", &[("o", "x"), ("c", "FAIL")]);
        }
        lap(play, "NO", &[("o", "x")]);
        assert_eq!(play.done("c", "FAIL"), ["PARK:unrouted"]);
        play.skipped.sort();
        assert_eq!(play.skipped, ["b1", "b2", "b3", "s3", "z1"]);
    });
    each_order(&with_a_node_after(), &MEMBERS, |play| {
        for _ in 0..3 {
            lap(play, "GO", &[("s", "x"), ("o", "x"), ("b", "x")]);
            play.done("c", "FAIL");
        }
        assert_eq!(play.log, ["z1"]);
    });
}

/// Two members in a row: the skip of the first closes the second.
#[test]
fn a_skip_closes_what_requires_it_at_the_same_lap() {
    let mut edges = LOOP.to_vec();
    edges.extend([("b", "d.r!", ""), ("o", "d.opt", ""), ("d", "c", "")]);
    each_order(&edges, &["p", "s", "o", "b", "d", "c"], |play| {
        lap(
            play,
            "GO",
            &[("s", "x"), ("o", "x"), ("b", "x"), ("d", "x")],
        );
        play.done("c", "FAIL");
        assert_eq!(lap(play, "NO", &[("o", "x")]), ["c2", "o2"]);
        assert_eq!(play.skipped, ["b2", "d2"]);
    });
}

/// Without a required input, `b` runs on `opt` alone and is skipped at no lap.
#[test]
fn a_node_without_a_required_input_runs_as_before() {
    let edges = LOOP.map(|(from, to, when)| (from, to.trim_end_matches('!'), when));
    each_order(&edges, &MEMBERS, |play| {
        lap(play, "GO", &[("s", "x"), ("o", "x"), ("b", "x")]);
        play.done("c", "FAIL");
        assert_eq!(lap(play, "NO", &[("o", "x")]), ["b2", "o2"]);
        assert_eq!(play.done("b", "x"), ["c2"]);
        assert_eq!(play.skipped, NOTHING);
    });
}

// A branch that avoids the loop, or enters it.

/// `p` enters the loop `a`, `b` on GO, and avoids it on NO.
const AROUND: [Edge; 7] = [
    ("start", "p", ""),
    ("p", "a", "GO"),
    ("p", "z", "NO"),
    ("a", "b", ""),
    ("b", "a", "FAIL"),
    ("b", "z", "PASS"),
    ("z", "end", ""),
];

#[test]
fn a_loop_never_entered_does_not_hold_the_node_after_it() {
    each_order(&AROUND, &["a", "b"], |play| {
        assert_eq!(play.done("p", "NO"), ["z1"]);
        play.skipped.sort();
        assert_eq!(play.skipped, ["a1", "b1"]);
        assert_eq!(play.done("z", "x"), ["END"]);
    });
}

#[test]
fn a_loop_entered_holds_the_node_after_it_until_its_exit() {
    each_order(&AROUND, &["a", "b"], |play| {
        assert_eq!(play.done("p", "GO"), ["a1"]);
        assert_eq!(play.done("a", "x"), ["b1"]);
        assert_eq!(play.done("b", "FAIL"), ["a2"]);
        assert_eq!(play.done("a", "x"), ["b2"]);
        assert_eq!(play.done("b", "PASS"), ["z1"]);
        assert_eq!(play.skipped, NOTHING);
    });
}

#[test]
fn a_first_node_that_takes_none_of_its_edges_stops_the_run() {
    each_order(&AROUND, &["a", "b"], |play| {
        assert_eq!(play.done("p", "HUM"), ["PARK:unrouted"]);
    });
}
