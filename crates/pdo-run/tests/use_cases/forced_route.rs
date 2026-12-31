//! A route forced to a branch not taken runs it, whatever the state of the Run:
//! halted, parked by its routing, failed, or still at work. The pruned nodes it
//! leads to are not settled any more, all of them in one step.

use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::domain::event::{Event, EventKind};
use pdo_run::domain::projection::project;
use pdo_run::domain::state::{NodeStatus, RunState, RunStatus};

use crate::end_race::command;
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};

/// `z → c → end` when `a` says GO, nothing else: `c` sorts before the node it
/// follows.
const ONE_WAY: [Edge; 4] = [
    ("start", "a", ""),
    ("a", "z", "GO"),
    ("z", "c", ""),
    ("c", "end", ""),
];

/// The loop `a ⇄ r` of one lap, left for `d → e → end` when `r` says PASS.
const LOOP_THEN_TWO: [Edge; 6] = [
    ("start", "a", ""),
    ("a", "r", ""),
    ("r", "a", "FAIL"),
    ("r", "d", "PASS"),
    ("d", "e", ""),
    ("e", "end", ""),
];
const ONE_LAP: &str = "  - { id: l, kind: bounded, members: [a, r], max_iter: 1 }\n";

fn force(from: &str, target: &str) -> serde_json::Value {
    serde_json::json!({ "kind": "force_route", "from": from, "target": target })
}

fn run(w: &World) -> RunState {
    state(w, "r1")
}

/// `ONE_WAY` once `a` said NO: parked, `z` and `c` skipped.
async fn parked() -> World {
    let w = launch(&yaml_of(&ONE_WAY, "a, z, c", "")).await;
    end(&w, false, "a", 1, "NO").await;
    assert_eq!(run(&w).awaiting_reason_code.as_deref(), Some("unrouted"));
    assert!(run(&w).is_pruned("z") && run(&w).is_pruned("c"));
    w
}

/// `LOOP_THEN_TWO` once its only lap failed: parked, `d` and `e` skipped.
async fn exhausted() -> World {
    let w = launch(&yaml_of(&LOOP_THEN_TWO, "a, r, d, e", ONE_LAP)).await;
    end(&w, false, "a", 1, "x").await;
    end(&w, false, "r", 1, "FAIL").await;
    let code = run(&w).awaiting_reason_code;
    assert_eq!(code.as_deref(), Some("region_exhausted"));
    assert!(run(&w).is_pruned("d") && run(&w).is_pruned("e"));
    w
}

/// Every state the log of `r1` went through since its first `after`.
fn states_since(w: &World, after: impl Fn(&Event) -> bool) -> Vec<RunState> {
    let events = w.store.events.lock().unwrap();
    let from = events.iter().position(after).unwrap();
    (from + 1..=events.len())
        .map(|n| project(&events[..n]).unwrap())
        .collect()
}

/// A sweep may read the log between any two of its events: `c` skipped while
/// `z` is not, or the reverse, would have it skip again what was just reset.
#[tokio::test]
async fn a_re_open_takes_back_every_skip_in_one_step() {
    let halting = [
        &ONE_WAY[..],
        &[("a", "s", "NO"), ("s", "end", ""), ("start", "k", "")],
    ]
    .concat();
    let yaml = yaml_of(&halting, "a, z, c, s, k", "").replace(
        "  - source: { node: s, port: out }\n",
        "  - source: { node: s, port: out }\n    reason: \"stopped\"\n",
    );
    for gesture in [
        force("a", "z"),
        serde_json::json!({ "kind": "reopen_run" }),
        serde_json::json!({ "kind": "resume_run" }),
    ] {
        let w = launch(&yaml).await;
        end(&w, false, "a", 1, "NO").await;
        end(&w, false, "s", 1, "x").await;
        assert_eq!(run(&w).status, RunStatus::Halted);
        assert!(run(&w).is_pruned("z") && run(&w).is_pruned("c"));

        command(&w, gesture.clone()).await;

        let reopened = |e: &Event| {
            let command = e.payload.as_ref().and_then(|p| p["command"].as_str());
            matches!(command, Some("reopen_run" | "resume_run"))
        };
        let first = &states_since(&w, reopened)[0];
        assert_eq!(first.status, RunStatus::Running, "{gesture}");
        assert_eq!(first.node_status("z"), None, "{gesture}");
        assert_eq!(first.node_status("c"), None, "{gesture}");
    }
}

#[tokio::test]
async fn a_route_forced_on_a_parked_run_runs_the_branch_not_taken() {
    let w = parked().await;
    let skipped = worktree(&w, "r1").join(".pdo/artifacts/z/iter-1/out/output.md");
    assert!(skipped.exists(), "the skip left an output");

    let answer = command(&w, force("a", "z")).await;

    assert_eq!(answer["spawned"][0]["node_id"], "z", "{answer}");
    assert_eq!(run(&w).status, RunStatus::Running);
    assert!(!skipped.exists(), "the output of the skip");
    advance_run(&w.runs, "r1").await;
    assert_eq!(run(&w).node_status("c"), None, "not skipped again");
    assert_eq!(end(&w, false, "z", 1, "x").await, ["c1"]);
    end(&w, false, "c", 1, "x").await;
    assert_eq!(run(&w).status, RunStatus::Completed);
    assert_eq!(starts(&w), ["a1", "z1", "c1"]);
}

#[tokio::test]
async fn a_route_forced_on_a_parked_run_past_a_skipped_node_leaves_it_skipped() {
    let w = parked().await;

    command(&w, force("a", "c")).await;

    assert!(run(&w).is_pruned("z"));
    end(&w, false, "c", 1, "x").await;
    assert_eq!(run(&w).status, RunStatus::Completed);
    assert_eq!(starts(&w), ["a1", "c1"]);
}

#[tokio::test]
async fn a_route_forced_out_of_an_exhausted_loop_runs_the_node_after_it() {
    for from in ["l", "r"] {
        let w = exhausted().await;

        let answer = command(&w, force(from, "d")).await;

        assert_eq!(answer["spawned"][0]["node_id"], "d", "{from}: {answer}");
        assert_eq!(run(&w).status, RunStatus::Running, "{from}");
        assert_eq!(end(&w, false, "d", 1, "x").await, ["e1"], "{from}");
        end(&w, false, "e", 1, "x").await;
        assert_eq!(run(&w).status, RunStatus::Completed, "{from}");
        assert_eq!(starts(&w), ["a1", "r1", "d1", "e1"], "{from}");
    }
}

/// `k` still works: the Run is neither parked nor over.
#[tokio::test]
async fn a_route_forced_while_another_branch_works_runs_the_branch_not_taken() {
    let edges = [&ONE_WAY[..], &[("start", "k", ""), ("k", "c", "")]].concat();
    for sweep_first in [false, true] {
        let w = launch(&yaml_of(&edges, "a, z, c, k", "")).await;
        end(&w, sweep_first, "a", 1, "NO").await;
        assert!(run(&w).is_pruned("z"));

        let answer = command(&w, force("a", "z")).await;

        assert_eq!(answer["spawned"][0]["node_id"], "z", "{answer}");
        end(&w, sweep_first, "k", 1, "x").await;
        assert_eq!(end(&w, sweep_first, "z", 1, "x").await, ["c1"]);
        end(&w, sweep_first, "c", 1, "x").await;
        assert_eq!(run(&w).status, RunStatus::Completed);
    }
}

#[tokio::test]
async fn a_route_forced_on_a_failed_run_runs_the_branch_not_taken() {
    let w = parked().await;
    let failed = event("r1", EventKind::RunFailed, None);
    w.runs.append_event().execute(&failed).await.unwrap();
    assert_eq!(run(&w).status, RunStatus::Failed);

    command(&w, force("a", "z")).await;

    assert_eq!(run(&w).node_status("z"), Some(&NodeStatus::Running));
}

/// `z` never ran, so it routes nothing: the Run says so again.
#[tokio::test]
async fn a_route_forced_from_a_skipped_node_leaves_the_run_parked() {
    let w = parked().await;

    command(&w, force("z", "c")).await;

    assert_eq!(run(&w).awaiting_reason_code.as_deref(), Some("unrouted"));
    assert_eq!(starts(&w), ["a1"]);
}

/// The user edits what parked the Run, then re-opens it.
#[tokio::test]
async fn a_parked_run_reopened_on_an_edited_condition_runs_the_branch() {
    let w = parked().await;
    let frozen = w.repo.path().join(".pdo/runs/r1/pipeline.yaml");
    let edited = yaml_of(&ONE_WAY, "a, z, c", "").replace("eq: GO", "eq: \"NO\"");
    std::fs::write(frozen, edited).unwrap();

    command(&w, serde_json::json!({ "kind": "reopen_run" })).await;

    assert_eq!(run(&w).node_status("z"), Some(&NodeStatus::Running));
    assert_eq!(run(&w).status, RunStatus::Running);
}

/// The user starts the skipped `z` by hand: what follows it runs too.
#[tokio::test]
async fn a_skipped_node_started_by_hand_on_a_parked_run_is_followed() {
    let w = parked().await;

    command(
        &w,
        serde_json::json!({ "kind": "start_node", "node_id": "z" }),
    )
    .await;
    let lap = run(&w).nodes["z"].iter;
    end(&w, false, "z", lap, "x").await;

    assert_eq!(run(&w).node_status("c"), Some(&NodeStatus::Running));
}

fn cap(laps: i64) -> serde_json::Value {
    serde_json::json!({ "kind": "set_region_max_iter", "region_id": "l", "max_iter": laps })
}

#[tokio::test]
async fn an_exhausted_loop_given_one_more_lap_leaves_for_the_node_after_it() {
    let w = exhausted().await;

    command(&w, cap(2)).await;
    assert_eq!(starts(&w).last().unwrap(), "a2");
    end(&w, false, "a", 2, "x").await;

    assert_eq!(end(&w, false, "r", 2, "PASS").await, ["d1"]);
    assert_eq!(end(&w, false, "d", 1, "x").await, ["e1"]);
    end(&w, false, "e", 1, "x").await;
    assert_eq!(run(&w).status, RunStatus::Completed);
}

#[tokio::test]
async fn an_exhausted_loop_given_no_more_lap_parks_and_skips_again() {
    let w = exhausted().await;

    command(&w, cap(1)).await;

    assert_eq!(run(&w).status, RunStatus::AwaitingUser);
    assert!(run(&w).is_pruned("d") && run(&w).is_pruned("e"));
    assert_eq!(starts(&w), ["a1", "r1"]);
}

/// `n` needs what `a` did not send: `x`, which feeds it too, does not launch it
/// when the Run is re-opened as it was.
#[tokio::test]
async fn a_parked_run_reopened_unchanged_launches_no_node_short_of_a_required_input() {
    let edges = [
        ("start", "a", ""),
        ("start", "x", ""),
        ("a", "n", "GO"),
        ("x", "n", ""),
        ("n", "end", ""),
    ];
    let yaml = yaml_of(&edges, "a, x, n", "").replace(
        "id: n, name: n, type: agent, isolated_worktree: false,",
        "id: n, name: n, type: agent, isolated_worktree: false, inputs: [{ name: a, required: true }, { name: x }],",
    );
    let w = launch(&yaml).await;
    end(&w, false, "a", 1, "NO").await;
    end(&w, false, "x", 1, "x").await;
    assert!(run(&w).is_parked_by_routing() && run(&w).is_pruned("n"));

    command(&w, serde_json::json!({ "kind": "reopen_run" })).await;

    assert!(run(&w).is_parked_by_routing(), "{:?}", kinds(&w, "r1"));
    assert!(run(&w).is_pruned("n"));
    assert_eq!(starts(&w).len(), 2);
}

/// Nothing is launched in a Run that is over: its skips stay.
#[tokio::test]
async fn a_route_forced_on_a_completed_run_leaves_its_skips() {
    let edges = [&ONE_WAY[..], &[("a", "end", "NO")]].concat();
    let w = launch(&yaml_of(&edges, "a, z, c", "")).await;
    end(&w, false, "a", 1, "NO").await;
    assert_eq!(run(&w).status, RunStatus::Completed);

    command(&w, force("a", "z")).await;

    assert_eq!(run(&w).status, RunStatus::Completed);
    assert!(run(&w).is_pruned("z") && run(&w).is_pruned("c"));
}

/// `q` follows `z` by an earlier route alone, no edge.
#[tokio::test]
async fn a_forced_route_reaches_what_an_earlier_one_leads_to() {
    let edges = [&ONE_WAY[..], &[("a", "q", "GO"), ("q", "end", "")]].concat();
    let w = launch(&yaml_of(&edges, "a, z, c, q", "")).await;
    end(&w, false, "a", 1, "NO").await;
    command(&w, force("z", "q")).await;

    command(&w, force("a", "z")).await;

    assert_eq!(end(&w, false, "z", 1, "x").await, ["q1"]);
    end(&w, false, "q", 1, "x").await;
    assert_eq!(run(&w).status, RunStatus::Completed);
}

/// The gestures that take skips back wait for the pass that is writing some:
/// read halfway, `z` would be reset and `c` skipped after it.
#[tokio::test]
async fn a_gesture_waits_for_the_pruning_in_progress() {
    for gesture in [
        force("a", "z"),
        serde_json::json!({ "kind": "start_node", "node_id": "z" }),
        serde_json::json!({ "kind": "reopen_run" }),
    ] {
        let w = parked().await;
        let pass = w.runs.begin_reset("r1").await;
        let before = kinds(&w, "r1").len();

        let (_, ()) = tokio::join!(command(&w, gesture.clone()), async {
            settle().await;
            assert_eq!(kinds(&w, "r1").len(), before, "{gesture}");
            drop(pass);
        });

        assert!(kinds(&w, "r1").len() > before, "{gesture}");
    }
}

/// A Retry of `k`, beside the loop, takes the Run out of its park, and `d` is
/// skipped again while the Run is at work. The lap given then, by any gesture,
/// still leads to it.
#[tokio::test]
async fn a_lap_given_to_a_run_a_retry_took_out_of_its_park_leaves_for_the_node_after_it() {
    let edges = [&LOOP_THEN_TWO[..], &[("start", "k", ""), ("k", "e", "")]].concat();
    let yaml = yaml_of(&edges, "a, r, d, e, k", ONE_LAP);
    let bump = serde_json::json!({ "kind": "bump_region", "region_id": "l", "additional_iter": 1 });
    let reopen = serde_json::json!({ "kind": "reopen_run" });
    for (gesture, edited) in [(bump, false), (cap(2), false), (reopen, true)] {
        let w = launch(&yaml).await;
        end(&w, false, "a", 1, "x").await;
        end(&w, false, "r", 1, "FAIL").await;
        let retry = RetryNode {
            run_id: "r1".into(),
            node_id: "k".into(),
            iter: None,
        };
        let retried = w.runs.retry_node(&Actor::LocalOperator, retry).await;
        assert_eq!(retried.status(), 200);
        settle().await;
        end(&w, false, "k", run(&w).nodes["k"].iter, "x").await;
        assert!(run(&w).is_pruned("d") && !run(&w).is_parked_by_routing());
        if edited {
            let frozen = w.repo.path().join(".pdo/runs/r1/pipeline.yaml");
            std::fs::write(frozen, yaml.replace("max_iter: 1", "max_iter: 2")).unwrap();
            // Only a Run that waits is re-opened: the stall sweep parked it.
            let mut stalled = event("r1", EventKind::RunInterrupted, None);
            stalled.payload =
                Some(serde_json::json!({ "reason_code": "run_stalled", "reason": "stalled" }));
            w.runs.append_event().execute(&stalled).await.unwrap();
        }

        command(&w, gesture.clone()).await;

        assert_eq!(run(&w).node_status("d"), None, "{gesture}");
        assert_eq!(end(&w, false, "a", 2, "x").await, ["r2"], "{gesture}");
        assert_eq!(end(&w, false, "r", 2, "PASS").await, ["d1"], "{gesture}");
    }
}
