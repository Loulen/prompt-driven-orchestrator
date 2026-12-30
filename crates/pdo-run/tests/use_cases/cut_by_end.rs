//! A Run that ends while a node still works, completed, skipped or failed: the
//! node is stopped, on the log and on its Runner, and says why. When the Run
//! ends does not change (CORE-720). The halt has its own tests (`halt_at_end`).

use pdo_kernel::Actor;
use pdo_run::application::events::append_event;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::scheduler::advance::{advance_run, maybe_complete_run};
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};
use pdo_session::domain::names::node_session_name;
use pdo_session::domain::pane::pane_snapshot_path;

use crate::end_by_node::{node_says, resume_run, Verdict, VERDICTS};
use crate::end_race::{assert_cancelled, cancel_run, command, pause_run, send};
use crate::fakes::*;
use crate::halt_at_end::{
    complete, complete_lap, ends, hold, waiting, GATE_BESIDE_A_COLLECTION, TWO_TOPICS,
};

/// `gate → end`, beside `slow`, which leads nowhere.
const GATE_BESIDE_SLOW: &str = r#"name: gate-beside-slow
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gate, name: Gate, type: agent, auto_fail: true, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: slow, name: Slow, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: gate, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: slow, port: task } }
  - { source: { node: gate, port: out }, target: { node: end, port: result } }
"#;

/// `gate → end`, beside `list → item`, a collection that leads nowhere.
fn gate_beside_a_collection() -> String {
    let to_end = "  - { source: { node: item, port: out }, target: { node: end, port: result } }\n";
    GATE_BESIDE_A_COLLECTION
        .replace(to_end, "")
        .replace(", reason: \"gate says stop\"", "")
}

const COMPLETED: &str = "the Run completed while this node was at work";

/// Why `slow` was stopped by the end `verdict` leads to.
fn why(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Fail => "the Run failed while this node was at work",
        Verdict::Skip => "the Run was skipped while this node was at work",
    }
}

async fn launched(yaml: &str) -> World {
    let w = world();
    seed_frozen(&w, "r1", yaml).await;
    advance_run(&w.runs, "r1").await;
    w
}

/// `gate` and `slow` at work.
async fn both_at_work() -> World {
    let w = launched(GATE_BESIDE_SLOW).await;
    assert_eq!(state(&w, "r1").nodes["slow"].status, NodeStatus::Running);
    w
}

fn stops(w: &World) -> usize {
    let log = kinds(w, "r1");
    log.iter().filter(|k| **k == EventKind::NodeStopped).count()
}

/// The Run ended on `end`, once, right after the one stop of `slow`, which says
/// `reason`; no session is left.
fn assert_cut(w: &World, end: EventKind, reason: &str) {
    let (run, log) = (state(w, "r1"), kinds(w, "r1"));
    assert_eq!(ends(w), vec![end.clone()], "{log:?}");
    assert_eq!(stops(w), 1, "{log:?}");
    assert!(log.ends_with(&[EventKind::NodeStopped, end]), "{log:?}");
    let slow = &run.nodes["slow"];
    assert_eq!(slow.status, NodeStatus::Stopped);
    assert_eq!(slow.failure_reason.as_deref(), Some(reason));
    assert!(slow.completed_at.is_some(), "its timer goes on");
    assert_no_session(w);
}

fn assert_no_session(w: &World) {
    let live = w.tmux.live.lock().unwrap().clone();
    assert!(live.is_empty(), "sessions left: {live:?}");
}

fn assert_untouched(w: &World) {
    let log = kinds(w, "r1");
    assert_eq!(state(w, "r1").status, RunStatus::Paused, "{log:?}");
    assert_eq!(state(w, "r1").nodes["slow"].status, NodeStatus::Running);
    assert_eq!((ends(w), stops(w)), (vec![], 0), "{log:?}");
    let slow = node_session_name("r1", "slow", 1);
    assert!(w.tmux.live.lock().unwrap().contains(&slow));
}

#[tokio::test]
async fn a_completion_stops_the_node_at_work_and_says_why() {
    let w = both_at_work().await;
    complete(&w, "gate", "done\n").await;
    settle().await;

    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    assert_cut(&w, EventKind::RunCompleted, COMPLETED);
}

#[tokio::test]
async fn the_end_a_node_asks_stops_the_node_at_work_and_says_why() {
    for verdict in VERDICTS {
        let w = both_at_work().await;
        node_says(&w, "gate", verdict).await;

        let run = state(&w, "r1");
        assert_eq!(run.status, verdict.status());
        assert_eq!(run.failure_reason.as_deref(), Some("gate says so"));
        assert_cut(&w, verdict.end(), why(verdict));
    }
}

/// The end-of-Run tidy kills the sessions without a look at their terminal: it
/// is saved before the end is written.
#[tokio::test]
async fn the_terminal_of_a_node_is_saved_before_the_end_that_cuts_it() {
    let ends = [None, Some(Verdict::Fail), Some(Verdict::Skip)];
    for verdict in ends {
        let w = both_at_work().await;
        let session = node_session_name("r1", "slow", 1);
        let shown = "halfway there\n".to_string();
        w.tmux.panes.lock().unwrap().insert(session, shown.clone());
        let end = verdict.map_or(EventKind::RunCompleted, Verdict::end);
        let written = hold(&w, end, None);

        match verdict {
            None => complete(&w, "gate", "done\n").await,
            Some(verdict) => node_says(&w, "gate", verdict).await,
        }
        settle().await;
        let saved = pane_snapshot_path(&w.repo.path().join(".pdo/runs/r1"), "slow", 1);
        let before_the_end = std::fs::read_to_string(&saved).ok();
        written.notify_one();
        settle().await;

        assert_eq!(before_the_end, Some(shown.clone()), "{verdict:?}");
        assert_eq!(std::fs::read_to_string(&saved).unwrap(), shown);
    }
}

/// Paused, the Run does not end: nothing of it is stopped before the resume.
#[tokio::test]
async fn an_end_asked_during_a_pause_stops_the_node_at_work_on_resume() {
    for (verdict, set_aside) in [
        (Verdict::Fail, false),
        (Verdict::Skip, false),
        (Verdict::Fail, true),
        (Verdict::Skip, true),
    ] {
        let w = both_at_work().await;
        command(&w, pause_run()).await;
        node_says(&w, "gate", verdict).await;
        assert_untouched(&w);
        if set_aside {
            let mut aside = event("r1", EventKind::RunSetAside, None);
            aside.payload = Some(serde_json::json!({ "runner": "r", "runner_name": "R" }));
            append_event(&w.runs, &aside).await.unwrap();
        }

        command(&w, resume_run()).await;
        assert_eq!(state(&w, "r1").status, verdict.status());
        assert_cut(&w, verdict.end(), why(verdict));
    }
}

#[tokio::test]
async fn a_completion_stops_every_lap_of_a_collection_at_work() {
    let w = launched(&gate_beside_a_collection()).await;
    complete(&w, "list", TWO_TOPICS).await;
    settle().await;
    assert_eq!(state(&w, "r1").nodes["item"].iterations.len(), 2);

    complete(&w, "gate", "done\n").await;
    settle().await;

    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::Completed, "{:?}", kinds(&w, "r1"));
    for lap in &run.nodes["item"].iterations {
        assert_eq!(lap.status, NodeStatus::Stopped, "lap {}", lap.iter);
    }
    assert_eq!(stops(&w), 2);
    assert_no_session(&w);
}

#[tokio::test]
async fn a_completion_stops_the_node_that_waits_for_its_user() {
    let w = both_at_work().await;
    let mut waits = event("r1", EventKind::NodeAwaitingUser, Some("slow"));
    waits.iter = Some(1);
    append_event(&w.runs, &waits).await.unwrap();
    let slow = state(&w, "r1").nodes["slow"].status.clone();
    assert_eq!(slow, NodeStatus::AwaitingUser);

    complete(&w, "gate", "done\n").await;
    settle().await;

    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::Completed, "{:?}", kinds(&w, "r1"));
    assert_eq!(run.awaiting_reason, None);
    assert_cut(&w, EventKind::RunCompleted, COMPLETED);
}

/// The Run is done once every expected node is: `slow` is not one of them.
#[tokio::test]
async fn a_completion_on_the_expected_nodes_stops_the_one_that_is_not() {
    let to_end = "  - { source: { node: gate, port: out }, target: { node: end, port: result } }\n";
    let w = launched(&GATE_BESIDE_SLOW.replace(to_end, "")).await;
    let shown = "halfway there\n".to_string();
    let session = node_session_name("r1", "slow", 1);
    w.tmux.panes.lock().unwrap().insert(session, shown.clone());
    complete(&w, "gate", "done\n").await;
    settle().await;
    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::Running, "{:?}", kinds(&w, "r1"));

    let expected = ["gate".to_string()];
    let written = hold(&w, EventKind::RunCompleted, None);
    let saved = pane_snapshot_path(&w.repo.path().join(".pdo/runs/r1"), "slow", 1);
    let (ended, before_the_end) = tokio::join!(
        maybe_complete_run(&w.runs, "r1", &expected, &run, false),
        async {
            settle().await;
            let before_the_end = std::fs::read_to_string(&saved).ok();
            written.notify_one();
            before_the_end
        }
    );
    settle().await;

    assert!(ended);
    assert_eq!(before_the_end, Some(shown));
    assert_cut(&w, EventKind::RunCompleted, COMPLETED);
}

/// `slow` completes while the end skips the branch not taken: what it did is
/// kept, the end cuts nothing.
#[tokio::test]
async fn a_node_that_completes_as_the_run_ends_is_not_stopped() {
    let to_end = "  - { source: { node: gate, port: out }, target: { node: end, port: result } }\n";
    let other_branch = "  - { source: { node: gate, port: out }, target: { node: other, port: task }, when: { verdict: { eq: pass } } }\n";
    let yaml = GATE_BESIDE_SLOW
        .replace("  - { id: end,", "  - { id: other, name: Other, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }\n  - { id: end,")
        .replace(to_end, &format!("{to_end}{other_branch}"));
    let w = launched(&yaml).await;
    let skip = hold(&w, EventKind::NodeCompleted, Some(("other", 1)));
    complete(&w, "gate", "---\nverdict: no\n---\n").await;
    settle().await;
    complete(&w, "slow", "done\n").await;
    assert_eq!(ends(&w), vec![], "the end is on its way");
    skip.notify_one();
    settle().await;

    let (run, log) = (state(&w, "r1"), kinds(&w, "r1"));
    assert_eq!(run.nodes["other"].status, NodeStatus::Skipped, "{log:?}");
    assert_eq!(run.nodes["slow"].status, NodeStatus::Completed, "{log:?}");
    assert_eq!(stops(&w), 0, "{log:?}");
    assert_eq!(ends(&w), vec![EventKind::RunCompleted], "{log:?}");
}

/// `slow` is on its way when `gate` ends the Run: the end waits for its start,
/// then stops it.
#[tokio::test]
async fn an_end_stops_the_node_whose_launch_is_under_way() {
    let first =
        "  - { source: { node: start, port: user_prompt }, target: { node: slow, port: task } }\n";
    let after_first = GATE_BESIDE_SLOW
        .replace(first, "  - { source: { node: start, port: user_prompt }, target: { node: first, port: task } }\n  - { source: { node: first, port: out }, target: { node: slow, port: task } }\n")
        .replace("  - { id: end,", "  - { id: first, name: First, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }\n  - { id: end,");
    for verdict in [None, Some(Verdict::Fail), Some(Verdict::Skip)] {
        let w = launched(&after_first).await;
        let launch = hold(&w, EventKind::NodeStarted, Some(("slow", 1)));
        complete(&w, "first", "done\n").await;
        settle().await;
        assert!(!state(&w, "r1").nodes.contains_key("slow"), "on its way");
        match verdict {
            None => complete(&w, "gate", "done\n").await,
            Some(verdict) => node_says(&w, "gate", verdict).await,
        }
        settle().await;
        assert_eq!(ends(&w), vec![], "{verdict:?}");

        launch.notify_one();
        settle().await;
        let end = verdict.map_or(EventKind::RunCompleted, Verdict::end);
        assert_cut(&w, end, verdict.map_or(COMPLETED, why));
    }
}

/// The pause comes before the end is written: it stops nothing, the resume does.
#[tokio::test]
async fn a_pause_before_the_end_leaves_the_node_at_work() {
    let w = both_at_work().await;
    let lock = w.runs.admission_lock().lock().await;
    complete(&w, "gate", "done\n").await;
    settle().await;
    command(&w, pause_run()).await;
    drop(lock);
    settle().await;
    assert_untouched(&w);

    command(&w, resume_run()).await;
    assert_cut(&w, EventKind::RunCompleted, COMPLETED);
}

#[tokio::test]
async fn a_cancel_before_the_end_stops_the_node_itself() {
    let w = both_at_work().await;
    let lock = w.runs.admission_lock().lock().await;
    complete(&w, "gate", "done\n").await;
    settle().await;
    let cancel = send(&w, cancel_run()).await;
    drop(lock);

    assert_eq!(cancel.await.unwrap().0, 200);
    settle().await;
    assert_cancelled(&w);
    assert_cut(&w, EventKind::RunHalted, "stopped_by_user");
}

#[tokio::test]
async fn a_run_that_waits_for_its_started_nodes_stops_none() {
    let w = launched(&waiting(GATE_BESIDE_SLOW)).await;
    complete(&w, "gate", "done\n").await;
    settle().await;
    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::Running, "{:?}", kinds(&w, "r1"));
    assert_eq!(run.nodes["slow"].status, NodeStatus::Running);

    complete(&w, "slow", "done\n").await;
    settle().await;
    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::Completed, "{:?}", kinds(&w, "r1"));
    assert_eq!(run.nodes["slow"].status, NodeStatus::Completed);
    assert_eq!(stops(&w), 0);
}

/// Reopened, then its `gate` run again: the Run ends again, without `slow`.
#[tokio::test]
async fn a_node_cut_by_the_end_is_not_launched_again_by_a_reopen_or_a_retry() {
    let w = both_at_work().await;
    complete(&w, "gate", "done\n").await;
    settle().await;
    assert_cut(&w, EventKind::RunCompleted, COMPLETED);

    command(&w, serde_json::json!({ "kind": "reopen_run" })).await;
    assert_no_session(&w);
    let retry = RetryNode {
        run_id: "r1".into(),
        node_id: "gate".into(),
        iter: None,
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
    assert_eq!(answer.status(), 200);
    settle().await;
    complete_lap(&w, "gate", state(&w, "r1").nodes["gate"].iter, "done\n").await;
    settle().await;

    let log = kinds(&w, "r1");
    assert_eq!(state(&w, "r1").status, RunStatus::Completed, "{log:?}");
    let events = w.store.events.lock().unwrap();
    let launches = events
        .iter()
        .filter(|e| e.kind == EventKind::NodeStarted && e.node_id.as_deref() == Some("slow"));
    assert_eq!(launches.count(), 1, "{log:?}");
    drop(events);
    assert_no_session(&w);
}
