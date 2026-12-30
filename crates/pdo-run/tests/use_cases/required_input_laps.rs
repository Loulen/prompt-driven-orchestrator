//! A node of a loop whose `required` input cannot arrive is skipped at the lap
//! in progress: what the log keeps of it, what a gesture on it then does, and
//! the Run that has nothing left to start.

use axum::response::Response;
use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::retry_preview::retry_preview;
use pdo_run::application::scheduler::advance::{complete_node, CompletionOrder};
use pdo_run::application::scheduler::stall::{reconcile_run_level_stall, StallPass};
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::end_race::{command, send};
use crate::fakes::*;
use crate::loop_laps::{end, ends_in_the_log, launch, starts, yaml_of, Edge};

/// `pick` says whether `build` gets its required input; `side` feeds its
/// optional one, and `check`, which closes the lap with or without `build`.
const LOOP: [Edge; 8] = [
    ("start", "pick", ""),
    ("pick", "build", "MUST"),
    ("pick", "side", ""),
    ("side", "build", ""),
    ("build", "check", ""),
    ("side", "check", ""),
    ("check", "pick", "FAIL"),
    ("check", "end", "PASS"),
];

const NOTHING: [&str; 0] = [];

/// `yaml`, the input `port` of `node` required.
fn requiring(yaml: &str, node: &str, port: &str) -> String {
    let whole = format!("id: {node}, name: {node}, ");
    let with = format!("{whole}inputs: [{{ name: {port}, required: true }}], ");
    assert!(yaml.contains(&whole));
    yaml.replace(&whole, &with)
}

async fn launched(max_iter: i64) -> World {
    let members = "pick, build, side, check";
    let looped =
        format!("  - {{ id: l, kind: bounded, members: [{members}], max_iter: {max_iter} }}\n");
    launch(&requiring(
        &yaml_of(&LOOP, members, &looped),
        "build",
        "pick",
    ))
    .await
}

/// The skips the scheduler recorded, in order: `build2`, `build` at lap 2.
fn skips(w: &World) -> Vec<String> {
    let events = w.store.events.lock().unwrap();
    events
        .iter()
        .filter(|e| e.kind == EventKind::NodeCompleted)
        .filter(|e| {
            let payload = e.payload.as_ref();
            payload.is_some_and(|p| p["skipped"].as_bool() == Some(true))
        })
        .map(|e| format!("{}{}", e.node_id.as_deref().unwrap(), e.iter.unwrap()))
        .collect()
}

/// A lap in which `build` gets its required input, up to the end of `check`.
async fn lap_with_build(w: &World, sweep_first: bool, lap: i64) {
    let on = |node: &str| vec![format!("{node}{lap}")];
    assert_eq!(end(w, sweep_first, "pick", lap, "MUST").await, on("side"));
    assert_eq!(end(w, sweep_first, "side", lap, "x").await, on("build"));
    assert_eq!(end(w, sweep_first, "build", lap, "x").await, on("check"));
}

/// A lap in which it does not: `check` starts without `build`.
async fn lap_without_build(w: &World, sweep_first: bool, lap: i64) {
    let on = |node: &str| vec![format!("{node}{lap}")];
    assert_eq!(end(w, sweep_first, "pick", lap, "x").await, on("side"));
    assert_eq!(end(w, sweep_first, "side", lap, "x").await, on("check"));
    assert_eq!(skips(w).last().unwrap(), &format!("build{lap}"));
}

/// Lap 1 with `build`, lap 2 without, `check` at work.
async fn skipped_at_lap_2(sweep_first: bool) -> World {
    let w = launched(3).await;
    lap_with_build(&w, sweep_first, 1).await;
    assert_eq!(end(&w, sweep_first, "check", 1, "FAIL").await, ["pick2"]);
    lap_without_build(&w, sweep_first, 2).await;
    w
}

fn build_output(w: &World, lap: i64) -> std::path::PathBuf {
    worktree(w, "r1").join(format!(".pdo/artifacts/build/iter-{lap}/out/output.md"))
}

async fn body(answer: Response) -> (u16, serde_json::Value) {
    let status = answer.status().as_u16();
    let bytes = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
    (status, serde_json::from_slice(&bytes.unwrap()).unwrap())
}

async fn retry_build(w: &World) {
    let command = RetryNode {
        run_id: "r1".into(),
        node_id: "build".into(),
        iter: None,
    };
    let (status, answer) = body(w.runs.retry_node(&Actor::LocalOperator, command).await).await;
    assert_eq!(status, 200, "{answer}");
    settle().await;
}

fn restart_build(lap: i64) -> serde_json::Value {
    serde_json::json!({ "kind": "restart_node", "node_id": "build", "iter": lap })
}

#[tokio::test]
async fn a_node_is_skipped_at_the_lap_its_required_input_is_missing_and_its_files_stay() {
    for sweep_first in [false, true] {
        let w = skipped_at_lap_2(sweep_first).await;

        assert_eq!(skips(&w), ["build2"]);
        let run = state(&w, "r1");
        let build = &run.nodes["build"];
        assert_eq!((build.iter, &build.status), (2, &NodeStatus::Skipped));
        let reason = build.skip_reason.as_deref().unwrap();
        assert!(reason.contains("required input 'pick'"), "{reason}");
        let of_lap_1 = std::fs::read_to_string(build_output(&w, 1)).unwrap();
        assert_eq!(of_lap_1, "---\nverdict: x\n---\n");
        let of_lap_2 = std::fs::read_to_string(build_output(&w, 2)).unwrap();
        assert!(!of_lap_2.contains("verdict: x"), "{of_lap_2}");

        end(&w, sweep_first, "check", 2, "PASS").await;
        assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    }
}

#[tokio::test]
async fn a_skip_keeps_the_file_its_lap_already_has() {
    let w = launched(3).await;
    lap_with_build(&w, false, 1).await;
    end(&w, false, "check", 1, "FAIL").await;
    let there = build_output(&w, 2);
    std::fs::create_dir_all(there.parent().unwrap()).unwrap();
    std::fs::write(&there, "already there").unwrap();

    lap_without_build(&w, false, 2).await;

    assert_eq!(std::fs::read_to_string(there).unwrap(), "already there");
}

#[tokio::test]
async fn a_node_skipped_at_a_lap_runs_the_next_one_its_required_input_arrives_at() {
    for sweep_first in [false, true] {
        let w = launched(3).await;
        lap_without_build(&w, sweep_first, 1).await;
        end(&w, sweep_first, "check", 1, "FAIL").await;
        lap_with_build(&w, sweep_first, 2).await;
        assert_eq!(state(&w, "r1").nodes["build"].status, NodeStatus::Completed);
    }
}

/// Skipped at every lap up to the cap, then given its input past it.
#[tokio::test]
async fn a_node_skipped_up_to_the_cap_runs_once_the_cap_is_raised() {
    for sweep_first in [false, true] {
        let w = launched(3).await;
        for lap in 1..=3 {
            lap_without_build(&w, sweep_first, lap).await;
            end(&w, sweep_first, "check", lap, "FAIL").await;
        }
        assert_eq!(skips(&w), ["build1", "build2", "build3"]);
        let run = state(&w, "r1");
        assert_eq!(
            run.awaiting_reason_code.as_deref(),
            Some("region_exhausted")
        );

        command(
            &w,
            serde_json::json!({ "kind": "set_region_max_iter", "region_id": "l", "max_iter": 4 }),
        )
        .await;

        assert_eq!(starts(&w).last().unwrap(), "pick4");
        lap_with_build(&w, sweep_first, 4).await;
    }
}

#[tokio::test]
async fn a_restart_of_the_skipped_lap_is_refused_naming_it() {
    let w = skipped_at_lap_2(false).await;
    let before = starts(&w);

    let (status, answer) = send(&w, restart_build(2)).await.await.unwrap();

    assert_eq!(status, 409, "{answer}");
    let message = answer["message"].as_str().unwrap();
    assert!(message.contains("iter 2"), "{message}");
    assert_eq!(starts(&w), before);
}

#[tokio::test]
async fn a_retry_during_the_lap_a_node_was_skipped_at_replays_that_lap() {
    let w = skipped_at_lap_2(false).await;
    retry_build(&w).await;

    assert_eq!(starts(&w).last().unwrap(), "build2");
    assert_eq!(state(&w, "r1").nodes["build"].status, NodeStatus::Running);
    assert!(build_output(&w, 1).exists());
    assert_eq!(end(&w, false, "build", 2, "x").await, ["check2"]);
    end(&w, false, "check", 2, "PASS").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

/// Its confirmation names the nodes whose files it resets.
#[tokio::test]
async fn a_retry_after_the_end_replays_the_lap_a_node_was_skipped_at() {
    let w = skipped_at_lap_2(false).await;
    end(&w, false, "check", 2, "PASS").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);

    let preview = retry_preview(&w.runs, "r1".into(), "build".into(), None).await;
    let (_, preview) = body(preview).await;
    assert_eq!(preview["with_artifacts"], serde_json::json!(["check"]));
    retry_build(&w).await;

    assert_eq!(starts(&w).last().unwrap(), "build2");
    assert!(build_output(&w, 1).exists());
    assert_eq!(end(&w, false, "build", 2, "x").await, ["check2"]);
    end(&w, false, "check", 2, "PASS").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

/// `after` needs `build`, both skipped at lap 2: a Retry of `build` plays lap 2
/// for both, during that lap as after the end.
#[tokio::test]
async fn a_retry_of_a_skipped_node_replays_its_lap_for_the_one_skipped_after_it() {
    let edges: [Edge; 7] = [
        ("start", "pick", ""),
        ("pick", "build", "MUST"),
        ("build", "after", ""),
        ("after", "check", ""),
        ("pick", "check", ""),
        ("check", "pick", "FAIL"),
        ("check", "end", "PASS"),
    ];
    let members = "pick, build, after, check";
    let looped = format!("  - {{ id: l, kind: bounded, members: [{members}], max_iter: 3 }}\n");
    let yaml = requiring(&yaml_of(&edges, members, &looped), "build", "pick");
    let yaml = requiring(&yaml, "after", "build");
    for sweep_first in [false, true] {
        for ended in [false, true] {
            let w = launch(&yaml).await;
            assert_eq!(end(&w, sweep_first, "pick", 1, "MUST").await, ["build1"]);
            assert_eq!(end(&w, sweep_first, "build", 1, "x").await, ["after1"]);
            assert_eq!(end(&w, sweep_first, "after", 1, "x").await, ["check1"]);
            assert_eq!(end(&w, sweep_first, "check", 1, "FAIL").await, ["pick2"]);
            assert_eq!(end(&w, sweep_first, "pick", 2, "x").await, ["check2"]);
            assert_eq!(skips(&w), ["build2", "after2"]);
            if ended {
                end(&w, sweep_first, "check", 2, "PASS").await;
                assert_eq!(state(&w, "r1").status, RunStatus::Completed);
            }

            retry_build(&w).await;

            assert_eq!(starts(&w).last().unwrap(), "build2");
            assert_eq!(end(&w, sweep_first, "build", 2, "x").await, ["after2"]);
            assert_eq!(end(&w, sweep_first, "after", 2, "x").await, ["check2"]);
            end(&w, sweep_first, "check", 2, "PASS").await;
            assert_eq!(state(&w, "r1").status, RunStatus::Completed);
        }
    }
}

#[tokio::test]
async fn a_reopen_after_the_end_leaves_the_skipped_lap_as_it_is() {
    let w = skipped_at_lap_2(false).await;
    end(&w, false, "check", 2, "PASS").await;
    let (started, skipped) = (starts(&w), skips(&w));

    command(&w, serde_json::json!({ "kind": "reopen_run" })).await;

    assert_eq!(starts(&w), started);
    assert_eq!(skips(&w), skipped);
    let build = &state(&w, "r1").nodes["build"];
    assert_eq!((build.iter, &build.status), (2, &NodeStatus::Skipped));
}

/// `gate` avoids the loop or enters it; `after` follows both.
const AROUND: [Edge; 6] = [
    ("start", "gate", ""),
    ("gate", "work", "ENTER"),
    ("gate", "after", "AVOID"),
    ("work", "judge", ""),
    ("judge", "work", "FAIL"),
    ("judge", "after", "PASS"),
];

async fn around() -> World {
    let mut edges = AROUND.to_vec();
    edges.push(("after", "end", ""));
    let looped = "  - { id: l, kind: bounded, members: [work, judge], max_iter: 3 }\n";
    launch(&yaml_of(&edges, "gate, work, judge, after", looped)).await
}

#[tokio::test]
async fn a_loop_the_run_avoids_is_skipped_and_the_node_after_it_starts() {
    for sweep_first in [false, true] {
        let w = around().await;
        assert_eq!(end(&w, sweep_first, "gate", 1, "AVOID").await, ["after1"]);
        let mut skipped = skips(&w);
        skipped.sort();
        assert_eq!(skipped, ["judge1", "work1"]);

        end(&w, sweep_first, "after", 1, "x").await;
        assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    }
}

#[tokio::test]
async fn the_node_after_a_loop_the_run_enters_waits_for_its_exit() {
    for sweep_first in [false, true] {
        let w = around().await;
        assert_eq!(end(&w, sweep_first, "gate", 1, "ENTER").await, ["work1"]);
        assert_eq!(end(&w, sweep_first, "work", 1, "x").await, ["judge1"]);
        assert_eq!(end(&w, sweep_first, "judge", 1, "FAIL").await, ["work2"]);
        assert_eq!(end(&w, sweep_first, "work", 2, "x").await, ["judge2"]);
        assert_eq!(end(&w, sweep_first, "judge", 2, "PASS").await, ["after1"]);
        assert_eq!(skips(&w), NOTHING);
    }
}

#[tokio::test]
async fn a_run_whose_node_takes_none_of_its_edges_waits_for_its_user_at_once() {
    for sweep_first in [false, true] {
        let w = around().await;
        assert_eq!(end(&w, sweep_first, "gate", 1, "neither").await, NOTHING);

        let run = state(&w, "r1");
        assert_eq!(run.status, RunStatus::AwaitingUser);
        let reason = run.awaiting_reason.as_deref().unwrap();
        assert!(reason.starts_with("unrouted: "), "{reason}");
        assert!(reason.contains("after"), "{reason}");
    }
}

/// The loop's exit is behind the skipped node: nothing closes the lap.
#[tokio::test]
async fn a_run_whose_loop_nothing_closes_waits_for_its_user_at_once() {
    let edges = [
        ("start", "pick", ""),
        ("pick", "build", "MUST"),
        ("build", "check", ""),
        ("check", "pick", "FAIL"),
        ("check", "end", "PASS"),
    ];
    let members = "pick, build, check";
    let looped = format!("  - {{ id: l, kind: bounded, members: [{members}], max_iter: 3 }}\n");
    let yaml = requiring(&yaml_of(&edges, members, &looped), "build", "pick");
    for sweep_first in [false, true] {
        let w = launch(&yaml).await;
        end(&w, sweep_first, "pick", 1, "MUST").await;
        end(&w, sweep_first, "build", 1, "x").await;
        assert_eq!(end(&w, sweep_first, "check", 1, "FAIL").await, ["pick2"]);
        assert_eq!(end(&w, sweep_first, "pick", 2, "x").await, NOTHING);

        let run = state(&w, "r1");
        assert_eq!(run.status, RunStatus::AwaitingUser);
        let reason = run.awaiting_reason.as_deref().unwrap();
        assert!(reason.starts_with("unrouted: "), "{reason}");
        assert!(
            reason.contains("pick") && reason.contains("build"),
            "{reason}"
        );
    }
}

/// `build` holds the only way to `End` and requires a file of `pick`; `side`,
/// which feeds its other input, ends last.
async fn build_holds_the_exit() -> World {
    let edges = [
        ("start", "pick", ""),
        ("pick", "build", "MUST"),
        ("pick", "side", ""),
        ("side", "build", ""),
        ("build", "pick", "FAIL"),
        ("build", "end", "PASS"),
    ];
    let members = "pick, side, build";
    let looped = format!("  - {{ id: l, kind: bounded, members: [{members}], max_iter: 3 }}\n");
    launch(&requiring(
        &yaml_of(&edges, members, &looped),
        "build",
        "pick",
    ))
    .await
}

/// The reasons the Run was parked for, in order.
fn parks(w: &World) -> Vec<String> {
    let events = w.store.events.lock().unwrap();
    let parks = events
        .iter()
        .filter(|e| e.kind == EventKind::RunInterrupted);
    parks
        .map(|e| {
            e.payload.as_ref().unwrap()["reason"]
                .as_str()
                .unwrap()
                .into()
        })
        .collect()
}

/// One park, which says that `build` is skipped and which input it misses.
fn assert_parked_once_for_build(w: &World) {
    let parks = parks(w);
    assert_eq!(parks.len(), 1, "{parks:#?}");
    let reason = &parks[0];
    assert!(reason.starts_with("unrouted: "), "{reason}");
    let first_line = reason.lines().next().unwrap();
    assert!(first_line.contains("'build' is skipped"), "{reason}");
    assert!(
        reason.contains("required input 'pick' of 'build'"),
        "{reason}"
    );
    assert!(!reason.contains("adjust the verdict"), "{reason}");
    assert_eq!(state(w, "r1").status, RunStatus::AwaitingUser);
}

#[tokio::test]
async fn a_wait_behind_a_skipped_node_names_it_and_its_input_at_each_lap() {
    for sweep_first in [false, true] {
        let w = build_holds_the_exit().await;
        end(&w, sweep_first, "pick", 1, "NO").await;
        assert_eq!(parks(&w), NOTHING, "side is at work");
        assert_eq!(end(&w, sweep_first, "side", 1, "x").await, NOTHING);
        assert_parked_once_for_build(&w);

        let w = build_holds_the_exit().await;
        end(&w, sweep_first, "pick", 1, "MUST").await;
        end(&w, sweep_first, "side", 1, "x").await;
        assert_eq!(end(&w, sweep_first, "build", 1, "FAIL").await, ["pick2"]);
        end(&w, sweep_first, "pick", 2, "NO").await;
        assert_eq!(end(&w, sweep_first, "side", 2, "x").await, NOTHING);
        assert_parked_once_for_build(&w);
    }
}

/// `side` is over in the log, its own completion not routed yet, when the one of
/// `pick` finds the Run at rest.
#[tokio::test]
async fn two_nodes_that_end_together_park_the_run_once_with_its_final_reason() {
    for order in [
        CompletionOrder::CompletionFirst,
        CompletionOrder::SweepFirst,
    ] {
        let w = build_holds_the_exit().await;
        end(&w, false, "pick", 1, "NO").await;
        ends_in_the_log(&w, "side", 1, "x").await;

        reconcile_run_level_stall(&w.runs, "r1", StallPass::Routed).await;
        assert_parked_once_for_build(&w);
        complete_node(&w.runs, "r1", "side", order, false).await;

        assert_parked_once_for_build(&w);
    }
}

/// The same with no required input: the reason is the one of the last to end.
#[tokio::test]
async fn two_branches_that_end_nowhere_together_park_the_run_once() {
    let edges = [
        ("start", "one", ""),
        ("start", "two", ""),
        ("one", "end", "PASS"),
        ("two", "end", "PASS"),
    ];
    for first in ["one", "two"] {
        let last = if first == "one" { "two" } else { "one" };
        let w = launch(&yaml_of(&edges, "one, two", "")).await;
        ends_in_the_log(&w, first, 1, "NO").await;
        ends_in_the_log(&w, last, 1, "NO").await;

        reconcile_run_level_stall(&w.runs, "r1", StallPass::Routed).await;
        for node in [first, last] {
            complete_node(&w.runs, "r1", node, CompletionOrder::CompletionFirst, false).await;
        }

        let parks = parks(&w);
        assert_eq!(parks.len(), 1, "{parks:#?}");
        let expected = format!("unrouted: node '{last}'");
        assert!(parks[0].starts_with(&expected), "{}", parks[0]);
    }
}

/// `pick` says whether `build` gets its required input; `side`, beside it, feeds
/// its optional one.
const SIDE_BY_SIDE: [Edge; 4] = [
    ("start", "pick", ""),
    ("start", "side", ""),
    ("pick", "build", "MUST"),
    ("side", "build", ""),
];

/// [`SIDE_BY_SIDE`] then `rest`, `pick` and `side` over in the log, in the order
/// `first`, `last`, neither completion routed yet.
async fn both_end_together(rest: &[Edge], nodes: &str, first: &str, last: &str) -> World {
    let edges = [&SIDE_BY_SIDE[..], rest].concat();
    let w = launch(&requiring(&yaml_of(&edges, nodes, ""), "build", "pick")).await;
    ends_in_the_log(&w, first, 1, "NO").await;
    ends_in_the_log(&w, last, 1, "NO").await;
    w
}

/// Which of the two ends last, each with and without a sweep first ([`end`]).
const BOTH_ENDS: [([&str; 2], bool); 4] = [
    (["pick", "side"], false),
    (["pick", "side"], true),
    (["side", "pick"], false),
    (["side", "pick"], true),
];

/// The completion of `node`, over in the log, is routed.
async fn is_routed(w: &World, sweep_first: bool, node: &str) {
    let order = if sweep_first {
        CompletionOrder::SweepFirst
    } else {
        CompletionOrder::CompletionFirst
    };
    complete_node(&w.runs, "r1", node, order, false).await;
}

/// The pass at rest runs before either completion is routed: it knows the skip
/// that the one of `pick` is about to record.
#[tokio::test]
async fn a_skip_still_to_record_is_already_the_reason_of_the_wait() {
    for ([first, last], sweep_first) in BOTH_ENDS {
        for routed_first in [first, last] {
            let rest = [("build", "end", "")];
            let w = both_end_together(&rest, "pick, side, build", first, last).await;

            reconcile_run_level_stall(&w.runs, "r1", StallPass::Routed).await;
            assert_parked_once_for_build(&w);
            let routed_last = if routed_first == first { last } else { first };
            for node in [routed_first, routed_last] {
                is_routed(&w, sweep_first, node).await;
            }

            assert_parked_once_for_build(&w);
            assert_eq!(skips(&w), ["build1"]);
        }
    }
}

/// The skip about to be recorded releases `join`: no stall.
#[tokio::test]
async fn a_run_that_a_skip_still_to_record_drives_on_does_not_wait() {
    let rest = [
        ("side", "join", ""),
        ("build", "join", ""),
        ("join", "end", ""),
    ];
    for ([first, last], sweep_first) in BOTH_ENDS {
        let w = both_end_together(&rest, "pick, side, build, join", first, last).await;

        reconcile_run_level_stall(&w.runs, "r1", StallPass::Routed).await;
        for node in [first, last] {
            is_routed(&w, sweep_first, node).await;
        }

        assert_eq!(parks(&w), NOTHING);
        assert_eq!(starts(&w).last().unwrap(), "join1");
        end(&w, false, "join", 1, "x").await;
        assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    }
}

/// One park, by the verdict of `node`: its edges and the advice to adjust it, on
/// top of any skip.
fn assert_parked_once_by_the_verdict_of(w: &World, node: &str) -> String {
    let parks = parks(w);
    assert_eq!(parks.len(), 1, "{parks:#?}");
    let reason = &parks[0];
    let first_line = reason.lines().next().unwrap();
    let expected = format!("unrouted: node '{node}'");
    assert!(first_line.starts_with(&expected), "{reason}");
    assert!(!first_line.contains("build"), "{reason}");
    assert!(reason.contains("not fired (read verdict=NONE)"), "{reason}");
    assert!(reason.contains("adjust the verdict"), "{reason}");
    reason.clone()
}

/// The Run went on without `build`: the verdict of `check` stops it, in a loop,
/// at laps 1 and 2, and outside one.
#[tokio::test]
async fn a_node_the_run_went_on_without_takes_no_blame_for_a_later_verdict() {
    for sweep_first in [false, true] {
        for lap in [1, 2] {
            let w = launched(3).await;
            if lap == 2 {
                lap_with_build(&w, sweep_first, 1).await;
                end(&w, sweep_first, "check", 1, "FAIL").await;
            }
            lap_without_build(&w, sweep_first, lap).await;
            assert_eq!(end(&w, sweep_first, "check", lap, "NONE").await, NOTHING);
            let reason = assert_parked_once_by_the_verdict_of(&w, "check");
            assert!(!reason.contains("required input"), "{reason}");
        }

        let rest = [
            ("side", "check", ""),
            ("build", "check", ""),
            ("check", "end", "PASS"),
        ];
        let edges = [&SIDE_BY_SIDE[..], &rest].concat();
        let yaml = yaml_of(&edges, "pick, side, build, check", "");
        let w = launch(&requiring(&yaml, "build", "pick")).await;
        end(&w, sweep_first, "pick", 1, "NO").await;
        assert_eq!(end(&w, sweep_first, "side", 1, "x").await, ["check1"]);
        end(&w, sweep_first, "check", 1, "NONE").await;
        let reason = assert_parked_once_by_the_verdict_of(&w, "check");
        assert!(!reason.contains("required input"), "{reason}");
    }
}

/// `other` could have led to `End` by itself: its verdict comes first, the skip
/// that closes the other way stays said.
#[tokio::test]
async fn a_verdict_beside_a_skipped_node_comes_before_it() {
    let rest = [
        ("start", "other", ""),
        ("build", "end", ""),
        ("other", "end", "PASS"),
    ];
    let edges = [&SIDE_BY_SIDE[..], &rest].concat();
    let yaml = yaml_of(&edges, "pick, side, build, other", "");
    for sweep_first in [false, true] {
        let w = launch(&requiring(&yaml, "build", "pick")).await;
        end(&w, sweep_first, "pick", 1, "NO").await;
        end(&w, sweep_first, "side", 1, "x").await;
        end(&w, sweep_first, "other", 1, "NONE").await;
        let reason = assert_parked_once_by_the_verdict_of(&w, "other");
        assert!(
            reason.contains("required input 'pick' of 'build'"),
            "{reason}"
        );
    }
}
