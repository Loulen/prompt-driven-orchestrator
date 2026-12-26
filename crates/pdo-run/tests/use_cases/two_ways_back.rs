//! A loop that two members send back to its first node: what the second of them
//! asks for never undoes what the first one, or a person, decided.

use std::sync::Arc;

use pdo_run::domain::state::RunStatus;

use crate::end_race::command;
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};

/// `c` leaves the loop for `z`.
const LEFT_FOR_Z: [Edge; 7] = [
    ("start", "a", ""),
    ("a", "c", ""),
    ("a", "d", ""),
    ("c", "a", "FAIL"),
    ("d", "a", "FAIL"),
    ("c", "z", "PASS"),
    ("z", "end", ""),
];

fn one_lap(edges: &[Edge], nodes: &str) -> String {
    let loops = "  - { id: l, kind: bounded, members: [a, c, d], max_iter: 1 }\n";
    yaml_of(edges, nodes, loops)
}

fn gesture(kind: &str) -> serde_json::Value {
    serde_json::json!({ "kind": kind })
}

fn force_c_to_z() -> serde_json::Value {
    serde_json::json!({ "kind": "force_route", "from": "c", "target": "z" })
}

fn reason(w: &World) -> String {
    state(w, "r1").awaiting_reason_code.unwrap_or_default()
}

/// Forced out of the exhausted loop by one member, the Run goes on to its end,
/// whichever of the two ended last.
#[tokio::test]
async fn a_route_forced_from_a_member_leaves_the_loop_the_other_one_exhausted() {
    for order in [["c", "d"], ["d", "c"]] {
        let w = launch(&one_lap(&LEFT_FOR_Z, "a, c, d, z")).await;
        end(&w, false, "a", 1, "x").await;
        for node in order {
            end(&w, false, node, 1, "FAIL").await;
        }
        assert_eq!(reason(&w), "region_exhausted");

        command(&w, force_c_to_z()).await;

        assert_eq!(starts(&w).last().unwrap(), "z1", "{order:?}");
        assert_eq!(state(&w, "r1").status, RunStatus::Running, "{order:?}");
        end(&w, false, "z", 1, "x").await;
        assert_eq!(state(&w, "r1").status, RunStatus::Completed, "{order:?}");
    }
}

/// The same while the other member still works, and runs out of laps after.
#[tokio::test]
async fn a_member_that_runs_out_of_laps_after_a_forced_route_does_not_park_the_run() {
    let w = launch(&one_lap(&LEFT_FOR_Z, "a, c, d, z")).await;
    end(&w, false, "a", 1, "x").await;
    end(&w, false, "c", 1, "NONE").await;
    command(&w, force_c_to_z()).await;
    assert_eq!(starts(&w).last().unwrap(), "z1");

    end(&w, false, "d", 1, "FAIL").await;

    assert_eq!(state(&w, "r1").status, RunStatus::Running);
    end(&w, false, "z", 1, "x").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

/// The loop was left, and the node after it has no way on: that node is why the
/// Run waits, before and after a Resume.
#[tokio::test]
async fn a_run_stuck_after_the_loop_names_the_node_that_is_stuck() {
    let mut edges = LEFT_FOR_Z.to_vec();
    edges[6] = ("z", "end", "GO");
    for kind in ["resume_run", "reopen_run"].repeat(6) {
        let w = launch(&one_lap(&edges, "a, c, d, z")).await;
        end(&w, false, "a", 1, "x").await;
        end(&w, false, "c", 1, "PASS").await;
        end(&w, false, "d", 1, "FAIL").await;
        end(&w, false, "z", 1, "NO").await;
        let before = state(&w, "r1").awaiting_reason;
        assert_eq!(reason(&w), "unrouted");

        command(&w, gesture(kind)).await;

        assert_eq!(state(&w, "r1").awaiting_reason, before, "{kind}");
    }
}

/// `d` read the Run at lap 1 and decides once `c` opened lap 3: it opens nothing,
/// and the loop still goes on to lap 4.
#[tokio::test]
async fn a_member_that_decides_two_laps_late_does_not_take_the_loop_back() {
    let loops = "  - { id: l, kind: bounded, members: [a, c, d], max_iter: 5, max_cost_usd: 99 }\n";
    let w = launch(&yaml_of(&LEFT_FOR_Z, "a, c, d, z", loops)).await;
    *w.disk.price.lock().unwrap() = Some(1.0);
    end(&w, false, "a", 1, "x").await;
    let slow = Arc::new(SlowCost::default());
    w.disk.slow_costs.lock().unwrap().push_back(slow.clone());

    tokio::join!(end(&w, false, "d", 1, "FAIL"), async {
        slow.reached.notified().await;
        assert_eq!(end(&w, false, "c", 1, "FAIL").await, ["a2"]);
        assert!(end(&w, false, "a", 2, "x").await.contains(&"c2".into()));
        assert_eq!(end(&w, false, "c", 2, "FAIL").await, ["a3"]);
        slow.go.notify_one();
    });

    assert_eq!(state(&w, "r1").loop_states["l"].current_iter, 3);
    assert!(end(&w, false, "a", 3, "x").await.contains(&"c3".into()));
    assert_eq!(end(&w, false, "c", 3, "FAIL").await, ["a4"]);
}

/// The way out forced from `d` leads to no end: once `c` reaches the cost cap, the
/// Run says so instead of staying at work with nobody in it.
#[tokio::test]
async fn a_forced_side_route_does_not_hide_the_cap_the_loop_reached() {
    let edges = [&LEFT_FOR_Z[..], &[("d", "s", "NEVER")]].concat();
    let loops = "  - { id: l, kind: bounded, members: [a, c, d], max_iter: 5, max_cost_usd: 3 }\n";
    for s_ends_first in [true, false] {
        let w = launch(&yaml_of(&edges, "a, c, d, z, s", loops)).await;
        *w.disk.price.lock().unwrap() = Some(1.0);
        end(&w, false, "a", 1, "x").await;
        end(&w, false, "d", 1, "NONE").await;
        let force = serde_json::json!({ "kind": "force_route", "from": "d", "target": "s" });
        command(&w, force).await;
        assert_eq!(starts(&w).last().unwrap(), "s1");

        if s_ends_first {
            end(&w, false, "s", 1, "x").await;
        }
        end(&w, false, "c", 1, "FAIL").await;
        if !s_ends_first {
            end(&w, false, "s", 1, "x").await;
        }

        assert_eq!(reason(&w), "region_budget_exhausted", "{s_ends_first}");
    }
}

/// The loop ran out, then a node that is not after it ended: a member with no way
/// back, or a node beside it. The loop is still what the Run waits for.
#[tokio::test]
async fn a_node_that_ends_after_the_loop_ran_out_does_not_take_the_blame() {
    let member = [
        ("start", "a", ""),
        ("a", "c", ""),
        ("a", "d", ""),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
    ];
    let beside = [&member[..], &[("start", "s", "")]].concat();
    let cap = serde_json::json!({ "kind": "set_region_max_iter", "region_id": "l", "max_iter": 1 });
    for (edges, nodes, last) in [
        (member.to_vec(), "a, c, d", "d"),
        (beside, "a, c, d, s", "s"),
    ] {
        for command_sent in [gesture("resume_run"), gesture("reopen_run"), cap.clone()] {
            let w = launch(&one_lap(&edges, nodes)).await;
            end(&w, false, "a", 1, "x").await;
            if last == "s" {
                end(&w, false, "d", 1, "x").await;
            }
            end(&w, false, "c", 1, "FAIL").await;
            end(&w, false, last, 1, "x").await;

            command(&w, command_sent.clone()).await;

            assert_eq!(reason(&w), "region_exhausted", "{last} {command_sent}");
        }
    }
}
