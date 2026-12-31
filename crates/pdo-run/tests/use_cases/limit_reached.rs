//! The « limit reached » edge of a loop (`limit: true`): followed when the loop asks
//! for one more lap and has none left, and only then.

use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::end_race::{command, pause_run};
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};
use crate::on_demand::prompt_of;

/// The verdict that stands for `limit: true` in the edges below.
const LIMIT: &str = "LIMIT";
const NOTHING: [&str; 0] = [];

/// `c` tests what `a` wrote: PASS leads to `ship`, a limit reached to `ask`.
const LOOP: [Edge; 7] = [
    ("start", "a", ""),
    ("a", "c", ""),
    ("c", "a", "FAIL"),
    ("c", "ship", "PASS"),
    ("c", "ask", LIMIT),
    ("ship", "end", ""),
    ("ask", "end", ""),
];

/// `c` and `d` both send the loop back to `a`; the edge is drawn from `c`.
const TWO_WAYS_BACK: [Edge; 9] = [
    ("start", "a", ""),
    ("a", "c", ""),
    ("a", "d", ""),
    ("c", "a", "FAIL"),
    ("d", "a", "FAIL"),
    ("c", "ship", "PASS"),
    ("c", "ask", LIMIT),
    ("ship", "end", ""),
    ("ask", "end", ""),
];

fn with_limits(edges: &[Edge], nodes: &str, loops: &str) -> String {
    yaml_of(edges, nodes, loops).replace("when: { verdict: { eq: LIMIT } }", "limit: true")
}

fn yaml(laps: i64) -> String {
    let loops = format!("  - {{ id: l, kind: bounded, members: [a, c], max_iter: {laps} }}\n");
    with_limits(&LOOP, "a, c, ship, ask", &loops)
}

async fn two_ways_back(laps: i64) -> World {
    let loops = format!("  - {{ id: l, kind: bounded, members: [a, c, d], max_iter: {laps} }}\n");
    launch(&with_limits(&TWO_WAYS_BACK, "a, c, d, ship, ask", &loops)).await
}

/// `lap` runs, `c` gives `verdict`. What that starts.
async fn lap(w: &World, sweep_first: bool, lap: i64, verdict: &str) -> Vec<String> {
    end(w, sweep_first, "a", lap, "x").await;
    end(w, sweep_first, "c", lap, verdict).await
}

fn skipped(w: &World, node: &str) -> bool {
    let run = state(w, "r1");
    let node = run.nodes.get(node);
    node.is_some_and(|n| n.status == NodeStatus::Skipped && n.pruned)
}

/// `node` ran and the Run ends on it, never having waited for the user.
async fn ends_after(w: &World, sweep_first: bool, node: &str) {
    assert_eq!(state(w, "r1").status, RunStatus::Running, "{node}");
    end(w, sweep_first, node, 1, "x").await;
    assert_eq!(state(w, "r1").status, RunStatus::Completed, "{node}");
}

/// Does the prompt of `ask` give it the output of `node` at `lap`?
fn ask_reads(w: &World, node: &str, lap: i64) -> bool {
    prompt_of(w, "r1", "ask", 1).contains(&format!("artifacts/{node}/iter-{lap}/out/output.md"))
}

fn on_the_loop(kind: &str, more: serde_json::Value) -> serde_json::Value {
    let mut sent = serde_json::json!({ "kind": kind, "region_id": "l" });
    let fields = more.as_object().unwrap().clone();
    sent.as_object_mut().unwrap().extend(fields);
    sent
}

fn code(w: &World) -> String {
    state(w, "r1").awaiting_reason_code.unwrap_or_default()
}

#[tokio::test]
async fn a_pass_leaves_by_its_own_exit_at_any_lap() {
    for sweep_first in [false, true] {
        for passes_at in [2, 5] {
            let w = launch(&yaml(5)).await;
            for failed in 1..passes_at {
                let next = format!("a{}", failed + 1);
                assert_eq!(lap(&w, sweep_first, failed, "FAIL").await, [next]);
            }
            assert_eq!(lap(&w, sweep_first, passes_at, "PASS").await, ["ship1"]);
            assert!(skipped(&w, "ask"), "lap {passes_at}");
            ends_after(&w, sweep_first, "ship").await;
        }
    }
}

#[tokio::test]
async fn a_fail_starts_the_next_lap_then_follows_the_edge_when_none_is_left() {
    for sweep_first in [false, true] {
        let w = launch(&yaml(5)).await;
        for failed in 1..5 {
            let next = format!("a{}", failed + 1);
            assert_eq!(lap(&w, sweep_first, failed, "FAIL").await, [next]);
        }
        assert_eq!(lap(&w, sweep_first, 5, "FAIL").await, ["ask1"]);
        assert!(skipped(&w, "ship"));
        assert!(ask_reads(&w, "c", 5));
        ends_after(&w, sweep_first, "ask").await;
    }
}

/// Given before the last lap ends, the laps are played first.
#[tokio::test]
async fn the_edge_follows_the_cap_in_force() {
    let more = [
        on_the_loop("bump_region", serde_json::json!({ "additional_iter": 1 })),
        on_the_loop("set_region_max_iter", serde_json::json!({ "max_iter": 3 })),
    ];
    for (sweep_first, gesture) in [(false, &more[0]), (true, &more[1])] {
        let w = launch(&yaml(2)).await;
        command(&w, gesture.clone()).await;
        lap(&w, sweep_first, 1, "FAIL").await;
        assert_eq!(lap(&w, sweep_first, 2, "FAIL").await, ["a3"], "{gesture}");
        assert_eq!(lap(&w, sweep_first, 3, "FAIL").await, ["ask1"], "{gesture}");
        assert!(ask_reads(&w, "c", 3));
        ends_after(&w, sweep_first, "ask").await;
    }
    // Lowered during the lap in progress: that lap is the last one.
    let w = launch(&yaml(5)).await;
    lap(&w, false, 1, "FAIL").await;
    let lowered = on_the_loop("set_region_max_iter", serde_json::json!({ "max_iter": 1 }));
    command(&w, lowered).await;
    assert_eq!(lap(&w, false, 2, "FAIL").await, ["ask1"]);
}

/// Given after the edge was followed, a lap runs beside its target, and the Run ends
/// all the same.
#[tokio::test]
async fn a_lap_given_once_the_edge_was_followed_does_not_start_its_target_again() {
    let w = launch(&yaml(1)).await;
    assert_eq!(lap(&w, false, 1, "FAIL").await, ["ask1"]);
    let one = serde_json::json!({ "additional_iter": 1 });
    command(&w, on_the_loop("bump_region", one)).await;
    assert_eq!(starts(&w), ["a1", "c1", "ask1", "a2"]);

    assert_eq!(lap(&w, false, 2, "FAIL").await, NOTHING);

    assert!(ask_reads(&w, "c", 1));
    ends_after(&w, false, "ask").await;
}

#[tokio::test]
async fn a_cost_cap_reached_waits_for_the_user_and_does_not_follow_the_edge() {
    let capped = yaml(5).replace("max_iter: 5", "max_iter: 5, max_cost_usd: 1");
    let w = launch(&capped).await;
    *w.disk.price.lock().unwrap() = Some(1.0);

    assert_eq!(lap(&w, false, 1, "FAIL").await, NOTHING);

    assert_eq!(code(&w), "region_budget_exhausted");
    assert!(!state(&w, "r1").nodes.contains_key("ask"));
}

#[tokio::test]
async fn a_loop_closed_by_hand_does_not_follow_the_edge() {
    for sweep_first in [false, true] {
        let w = launch(&yaml(1)).await;
        command(&w, on_the_loop("end_region", serde_json::json!({}))).await;

        assert_eq!(lap(&w, sweep_first, 1, "FAIL").await, NOTHING);

        let run = state(&w, "r1");
        assert_eq!(run.status, RunStatus::AwaitingUser);
        assert_eq!(code(&w), "region_ended_unrouted");
        let message = run.awaiting_reason.unwrap_or_default();
        assert!(
            message.contains("ask  limit reached  => not fired"),
            "{message}"
        );
    }
}

/// A condition on `iter` stays a condition: a PASS at the last lap follows it too, and
/// it does not follow the laps given.
#[tokio::test]
async fn a_condition_on_iter_behaves_as_before_beside_the_edge() {
    let edges = [&LOOP[..], &[("c", "log", "LAST"), ("log", "end", "")]].concat();
    let loops = "  - { id: l, kind: bounded, members: [a, c], max_iter: 2 }\n";
    let yaml = with_limits(&edges, "a, c, ship, ask, log", loops)
        .replace("{ verdict: { eq: LAST } }", "{ iter: { gte: 2 } }");
    for (verdict, started) in [("PASS", ["log1", "ship1"]), ("FAIL", ["ask1", "log1"])] {
        let w = launch(&yaml).await;
        lap(&w, false, 1, "FAIL").await;
        assert_eq!(lap(&w, false, 2, verdict).await, started);
    }
}

/// Either member asks, whichever ends last: the loop leaves once, when its last lap is
/// over, and `ask` reads the member that asked.
#[tokio::test]
async fn the_target_reads_the_output_of_the_member_that_asked() {
    let cases = [
        (["c", "d"], ["FAIL", "NONE"], "c"),
        (["d", "c"], ["NONE", "FAIL"], "c"),
        (["c", "d"], ["NONE", "FAIL"], "d"),
        (["d", "c"], ["FAIL", "NONE"], "d"),
        (["c", "d"], ["FAIL", "FAIL"], "c"),
        (["d", "c"], ["FAIL", "FAIL"], "c"),
    ];
    for sweep_first in [false, true] {
        for (order, verdicts, asker) in cases {
            let case = format!("{order:?} {verdicts:?} {sweep_first}");
            let w = two_ways_back(1).await;
            end(&w, sweep_first, "a", 1, "x").await;

            let first = end(&w, sweep_first, order[0], 1, verdicts[0]).await;
            assert_eq!(first, NOTHING, "{case}");
            let last = end(&w, sweep_first, order[1], 1, verdicts[1]).await;
            assert_eq!(last, ["ask1"], "{case}");

            let other = if asker == "c" { "d" } else { "c" };
            assert!(ask_reads(&w, asker, 1), "{case}");
            assert!(!ask_reads(&w, other, 1), "{case}");
            ends_after(&w, sweep_first, "ask").await;
        }
    }
}

/// The edge may be drawn from a member that did not run at all.
#[tokio::test]
async fn an_edge_drawn_from_a_member_that_never_ran_is_followed() {
    let edges = [
        ("start", "a", ""),
        ("a", "c", ""),
        ("a", "fix", "FIX"),
        ("fix", "c", ""),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
        ("fix", "ask", LIMIT),
        ("ask", "end", ""),
    ];
    let loops = "  - { id: l, kind: bounded, members: [a, c, fix], max_iter: 2 }\n";
    let w = launch(&with_limits(&edges, "a, c, fix, ask", loops)).await;
    lap(&w, false, 1, "FAIL").await;

    assert_eq!(lap(&w, false, 2, "FAIL").await, ["ask1"]);

    assert!(ask_reads(&w, "c", 2));
    ends_after(&w, false, "ask").await;
}

/// `ask` is also fed by `log`, which runs beside the loop: it waits for both, and runs
/// without the loop's output when the loop passes.
#[tokio::test]
async fn a_target_fed_by_another_branch_waits_for_the_loop_to_be_decided() {
    let edges = [&LOOP[..], &[("start", "log", ""), ("log", "ask", "")]].concat();
    let loops = "  - { id: l, kind: bounded, members: [a, c], max_iter: 2 }\n";
    let yaml = with_limits(&edges, "a, c, ship, ask, log", loops);
    for sweep_first in [false, true] {
        for log_first in [false, true] {
            for (verdict, started) in [("FAIL", vec!["ask1"]), ("PASS", vec!["ask1", "ship1"])] {
                let case = format!("{sweep_first} {log_first} {verdict}");
                let w = launch(&yaml).await;
                if log_first {
                    assert_eq!(end(&w, sweep_first, "log", 1, "x").await, NOTHING, "{case}");
                }
                lap(&w, sweep_first, 1, "FAIL").await;
                let mut by_the_loop = lap(&w, sweep_first, 2, verdict).await;
                if !log_first {
                    by_the_loop.extend(end(&w, sweep_first, "log", 1, "x").await);
                    by_the_loop.sort();
                }
                assert_eq!(by_the_loop, started, "{case}");
                assert_eq!(ask_reads(&w, "c", 2), verdict == "FAIL", "{case}");
                assert!(ask_reads(&w, "log", 1), "{case}");
            }
        }
    }
}

/// Into `End`, the edge ends the Run; with a `reason:` it halts it.
#[tokio::test]
async fn an_edge_into_the_end_ends_the_run() {
    let edges = [&LOOP[..4], &[("c", "end", LIMIT), ("ship", "end", "")]].concat();
    let loops = "  - { id: l, kind: bounded, members: [a, c], max_iter: 2 }\n";
    let yaml = with_limits(&edges, "a, c, ship", loops);
    let halting = yaml.replace(
        "limit: true",
        "limit: true\n    reason: out of laps at {{iter}}",
    );
    for sweep_first in [false, true] {
        for (yaml, status) in [(&yaml, RunStatus::Completed), (&halting, RunStatus::Halted)] {
            let w = launch(yaml).await;
            lap(&w, sweep_first, 1, "FAIL").await;
            assert_eq!(state(&w, "r1").status, RunStatus::Running);
            lap(&w, sweep_first, 2, "FAIL").await;
            assert_eq!(state(&w, "r1").status, status, "{sweep_first}");
        }
        let w = launch(&halting).await;
        assert_eq!(lap(&w, sweep_first, 1, "PASS").await, ["ship1"]);
        ends_after(&w, sweep_first, "ship").await;
    }
}

/// `ask` leads back to the loop: with the laps a person then gives, it runs again when
/// they run out.
#[tokio::test]
async fn a_target_that_leads_back_to_the_loop_runs_each_time_the_laps_run_out() {
    let edges = [&LOOP[..6], &[("ask", "a", "AGAIN"), ("ask", "end", "STOP")]].concat();
    let loops = "  - { id: l, kind: bounded, members: [a, c], max_iter: 1 }\n";
    let w = launch(&with_limits(&edges, "a, c, ship, ask", loops)).await;
    assert_eq!(lap(&w, false, 1, "FAIL").await, ["ask1"]);
    let one = serde_json::json!({ "additional_iter": 1 });
    command(&w, on_the_loop("bump_region", one)).await;
    end(&w, false, "ask", 1, "AGAIN").await;

    assert_eq!(lap(&w, false, 2, "FAIL").await, ["ask2"]);

    end(&w, false, "ask", 2, "STOP").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

/// The last lap ends while the Run is paused: the edge is followed on Resume.
#[tokio::test]
async fn the_edge_is_followed_when_a_paused_run_resumes() {
    let w = launch(&yaml(1)).await;
    end(&w, false, "a", 1, "x").await;
    command(&w, pause_run()).await;
    assert_eq!(end(&w, false, "c", 1, "FAIL").await, NOTHING);

    command(&w, serde_json::json!({ "kind": "resume_run" })).await;

    assert_eq!(starts(&w), ["a1", "c1", "ask1"]);
    ends_after(&w, false, "ask").await;
}
