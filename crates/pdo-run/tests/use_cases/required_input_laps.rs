//! A node of a loop whose `required` input cannot arrive is skipped at the lap
//! in progress: what the log keeps of it, what a gesture on it then does, and
//! the Run that has nothing left to start.

use axum::response::Response;
use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::retry_preview::retry_preview;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::end_race::{command, send};
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};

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
