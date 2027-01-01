//! A join of a bounded loop waits for its feeders at every lap, through the
//! tail of a completion, a Pause and a Retry: each node runs each lap once.

use pdo_kernel::Actor;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::scheduler::advance::{advance_run, complete_node, CompletionOrder};
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::RunStatus;

use crate::end_race::{command, pause_run};
use crate::fakes::*;

/// From, to, the verdict that fires it (empty: always).
pub type Edge = (&'static str, &'static str, &'static str);

/// `b` runs between `a` and the join `c`, which `a` feeds too.
const TRIANGLE: [Edge; 6] = [
    ("start", "a", ""),
    ("a", "b", ""),
    ("b", "c", ""),
    ("a", "c", ""),
    ("c", "a", "FAIL"),
    ("c", "end", "PASS"),
];

/// `u` feeds `t` on GO only; the join `c` is fed by `b` and `t`.
const OPTIONAL_BRANCH: [Edge; 8] = [
    ("start", "a", ""),
    ("a", "b", ""),
    ("a", "u", ""),
    ("u", "t", "GO"),
    ("t", "c", ""),
    ("b", "c", ""),
    ("c", "a", "FAIL"),
    ("c", "end", "PASS"),
];

/// `c` alone decides the lap; `slow` and `b` feed the join `j`.
const STRAGGLER: [Edge; 9] = [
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

/// The Run `r1` of the loop `members` over `edges`, launched.
async fn launched(edges: &[Edge], members: &str) -> World {
    let looped = format!("  - {{ id: l, kind: bounded, members: [{members}], max_iter: 3 }}\n");
    launch(&yaml_of(edges, members, &looped)).await
}

/// The Run `r1` of `yaml`, launched.
pub async fn launch(yaml: &str) -> World {
    let w = world();
    seed_frozen(&w, "r1", yaml).await;
    advance_run(&w.runs, "r1").await;
    w
}

/// The pipeline of `nodes` over `edges`, with the `loops` entries.
pub fn yaml_of(edges: &[Edge], nodes: &str, loops: &str) -> String {
    let mut yaml = String::from(
        "name: laps\nversion: \"1.0\"\nnodes:\n  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }\n  - { id: end, name: End, type: end, inputs: [{ name: result }] }\n",
    );
    for id in nodes.split(", ") {
        yaml += &format!(
            "  - {{ id: {id}, name: {id}, type: agent, isolated_worktree: false, outputs: [{{ name: out }}] }}\n"
        );
    }
    yaml += "edges:\n";
    for (from, to, when) in edges {
        let port = if *from == "start" {
            "user_prompt"
        } else {
            "out"
        };
        let into = if *to == "end" { "result" } else { *from };
        yaml += &format!("  - source: {{ node: {from}, port: {port} }}\n    target: {{ node: {to}, port: {into} }}\n");
        if !when.is_empty() {
            yaml += &format!("    when: {{ verdict: {{ eq: {when} }} }}\n");
        }
    }
    if !loops.is_empty() {
        yaml += &format!("loops:\n{loops}");
    }
    yaml
}

/// Every launch of the Run, in order: `b2`, `b` at lap 2.
pub fn starts(w: &World) -> Vec<String> {
    let events = w.store.events.lock().unwrap();
    events
        .iter()
        .filter(|e| e.kind == EventKind::NodeStarted)
        .map(|e| format!("{}{}", e.node_id.as_deref().unwrap(), e.iter.unwrap()))
        .collect()
}

/// `node` ends `lap` with `verdict`, and the Run goes on in the order of a
/// `pdo complete`, or of a « Mark done » (`sweep_first`). What that started.
pub async fn end(w: &World, sweep_first: bool, node: &str, lap: i64, verdict: &str) -> Vec<String> {
    let before = starts(w).len();
    log_end(w, node, lap, verdict).await;
    route(w, sweep_first, node).await;
    let mut started = starts(w).split_off(before);
    started.sort();
    started
}

/// The first half of [`end`]: the end of `node` is in the log, nothing follows yet.
pub async fn log_end(w: &World, node: &str, lap: i64, verdict: &str) {
    let dir = worktree(w, "r1").join(format!(".pdo/artifacts/{node}/iter-{lap}/out"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("output.md"),
        format!("---\nverdict: {verdict}\n---\n"),
    )
    .unwrap();
    let mut ended = event("r1", EventKind::NodeCompleted, Some(node));
    ended.iter = Some(lap);
    // After the start of the node, which the log dates by the clock.
    ended.ts = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    w.runs.append_event().execute(&ended).await.unwrap();
}

/// The second half of [`end`]: what follows the end of `node`.
pub async fn route(w: &World, sweep_first: bool, node: &str) {
    let order = if sweep_first {
        CompletionOrder::SweepFirst
    } else {
        CompletionOrder::CompletionFirst
    };
    complete_node(&w.runs, "r1", node, order, false).await;
}

const NOTHING: [&str; 0] = [];

#[tokio::test]
async fn a_join_starts_once_when_a_branch_not_taken_is_the_last_to_be_decided() {
    for sweep_first in [false, true] {
        let w = launched(&OPTIONAL_BRANCH, "a, b, u, t, c").await;
        assert_eq!(end(&w, sweep_first, "a", 1, "x").await, ["b1", "u1"]);
        end(&w, sweep_first, "b", 1, "x").await;
        assert_eq!(end(&w, sweep_first, "u", 1, "GO").await, ["t1"]);
        assert_eq!(end(&w, sweep_first, "t", 1, "x").await, ["c1"]);
        assert_eq!(end(&w, sweep_first, "c", 1, "FAIL").await, ["a2"]);
        assert_eq!(end(&w, sweep_first, "a", 2, "x").await, ["b2", "u2"]);
        assert_eq!(end(&w, sweep_first, "b", 2, "x").await, NOTHING);
        assert_eq!(end(&w, sweep_first, "u", 2, "NO").await, ["c2"]);
        end(&w, sweep_first, "c", 2, "PASS").await;
        assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    }
}

#[tokio::test]
async fn a_member_late_by_a_lap_runs_the_lap_in_progress_once_and_its_join_after_it() {
    for sweep_first in [false, true] {
        let w = launched(&STRAGGLER, "a, b, c, slow, j").await;
        end(&w, sweep_first, "a", 1, "x").await;
        end(&w, sweep_first, "b", 1, "x").await;
        assert_eq!(end(&w, sweep_first, "c", 1, "FAIL").await, ["a2"]);
        assert_eq!(end(&w, sweep_first, "a", 2, "x").await, ["b2", "c2"]);
        assert_eq!(end(&w, sweep_first, "b", 2, "x").await, NOTHING);
        assert_eq!(end(&w, sweep_first, "slow", 1, "x").await, ["slow2"]);
        assert_eq!(end(&w, sweep_first, "slow", 2, "x").await, ["j2"]);
    }
}

/// The triangle at lap 2, `b` at work and `c` waiting for it.
async fn b_at_work_at_lap_2() -> World {
    let w = launched(&TRIANGLE, "a, b, c").await;
    end(&w, false, "a", 1, "x").await;
    end(&w, false, "b", 1, "x").await;
    end(&w, false, "c", 1, "FAIL").await;
    assert_eq!(end(&w, false, "a", 2, "x").await, ["b2"]);
    w
}

#[tokio::test]
async fn a_feeder_that_ends_while_the_run_is_paused_starts_the_join_once_on_resume() {
    let w = b_at_work_at_lap_2().await;
    command(&w, pause_run()).await;
    assert_eq!(end(&w, false, "b", 2, "x").await, NOTHING);

    command(&w, serde_json::json!({ "kind": "resume_run" })).await;

    assert_eq!(starts(&w), ["a1", "b1", "c1", "a2", "b2", "c2"]);
}

/// Lap 2 leads to neither `b` nor `s`: the join runs the lap they ran, once,
/// though `s` ended it late, while the Run was paused.
#[tokio::test]
async fn a_join_no_later_lap_leads_to_runs_the_lap_of_its_feeders_on_resume() {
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
    let w = launched(&edges, "a, b, s, j, c").await;
    end(&w, false, "a", 1, "GO").await;
    end(&w, false, "b", 1, "OK").await;
    end(&w, false, "c", 1, "FAIL").await;
    assert_eq!(end(&w, false, "a", 2, "NO").await, ["c2"]);
    command(&w, pause_run()).await;
    assert_eq!(end(&w, false, "s", 1, "OK").await, NOTHING);
    command(&w, serde_json::json!({ "kind": "resume_run" })).await;
    assert_eq!(starts(&w).last().unwrap(), "j1");

    end(&w, false, "c", 2, "PASS").await;
    end(&w, false, "j", 1, "x").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    assert_eq!(starts(&w).iter().filter(|s| *s == "j1").count(), 1);
}

#[tokio::test]
async fn a_feeder_retried_at_lap_2_runs_that_lap_again_then_the_join_does() {
    let w = b_at_work_at_lap_2().await;
    assert_eq!(end(&w, false, "b", 2, "x").await, ["c2"]);
    // No edge reads this verdict: the Run waits for its user on lap 2.
    end(&w, false, "c", 2, "HUM").await;

    let retry = RetryNode {
        run_id: "r1".into(),
        node_id: "b".into(),
        iter: None,
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
    assert_eq!(answer.status(), 200);
    settle().await;
    assert_eq!(starts(&w)[6..], ["b2"]);
    assert_eq!(end(&w, false, "b", 2, "x").await, ["c2"]);
}
