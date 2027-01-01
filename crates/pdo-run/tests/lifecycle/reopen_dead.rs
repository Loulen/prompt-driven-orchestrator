//! `reopen_run` on a Run parked by dead sessions: which laps start again, and
//! what the answer says of them; then the answer on a finished Run, whose nodes
//! the scheduler's tick starts.

use std::sync::Arc;

use axum::http::StatusCode;
use pdo_session::application::ports::Tmux;
use pretty_assertions::assert_eq;
use serde_json::{json, Value};

use crate::harness::event_log::{project, EventKind, NodeStatus, RunState, RunStatus};
use crate::harness::*;
use crate::helpers::*;

/// `start → a, b → end`: two agents side by side.
const PAIR: &str = r#"
  - { source: { node: start, port: user_prompt }, target: { node: a, port: in } }
  - { source: { node: start, port: user_prompt }, target: { node: b, port: in } }
"#;

/// `start → w → c`, `c` sending `w` round again: a loop of five laps.
const LOOP: &str = r#"
  - { source: { node: start, port: user_prompt }, target: { node: w, port: in } }
  - { source: { node: w, port: out }, target: { node: c, port: in } }
  - { source: { node: c, port: out }, target: { node: w, port: in } }
  - { source: { node: c, port: out }, target: { node: end, port: result } }
loops:
  - { id: turn, kind: bounded, members: [w, c], max_iter: 5 }
"#;

/// `start → plan → fan → end`, `fan` once per item of `plan`.
const FAN_OUT: &str = r#"
  - { source: { node: start, port: user_prompt }, target: { node: plan, port: in } }
  - { source: { node: plan, port: out }, target: { node: fan, port: in } }
  - { source: { node: fan, port: out }, target: { node: end, port: result } }
loops:
  - { id: items, kind: collection, over: items, members: [fan] }
"#;

fn yaml(agents: &[&str], edges: &str) -> String {
    let agents: String = agents
        .iter()
        .map(|id| {
            format!(
                "  - {{ id: {id}, name: {id}, type: agent, isolated_worktree: false, \
                 inputs: [ {{ name: in }} ], outputs: [ {{ name: out }} ] }}\n"
            )
        })
        .collect();
    format!("name: p\nversion: \"1.0\"\nnodes:\n{START_END_YAML}{agents}edges:{edges}")
}

const RUN: &str = "r";

/// One Run over its own repository, its log seeded by hand.
struct Parked {
    state: Arc<TestState>,
    tmux: Arc<dyn Tmux>,
    _root: tempfile::TempDir,
}

impl Parked {
    async fn new(yaml: &str, log: &[(EventKind, &str, i64)]) -> Self {
        let root = tempfile::tempdir().unwrap();
        let tmux: Arc<dyn Tmux> = Arc::new(pdo_session::adapters::tmux::TmuxCli::for_daemon(
            next_test_daemon_port(),
        ));
        let build = Build {
            tmux: Some(tmux.clone()),
            ..Build::default()
        };
        let state = build_with(root.path().to_path_buf(), None, build).await;
        seed_adr25_run(root.path(), &state, RUN, "p", yaml, &[]).await;
        let parked = Self {
            state,
            tmux,
            _root: root,
        };
        parked.log(log).await;
        parked
    }

    async fn log(&self, events: &[(EventKind, &str, i64)]) {
        for (kind, node, iter) in events {
            let payload = (*kind == EventKind::NodeInterrupted)
                .then(|| json!({ "reason": "session_died: gone", "reason_code": "session_died" }));
            let event = seed_event(RUN, kind.clone(), Some(node), Some(*iter), payload);
            append_event(&self.state, &event).await.unwrap();
        }
    }

    async fn run_event(&self, kind: EventKind, payload: Value) {
        let event = seed_event(RUN, kind, None, None, Some(payload));
        append_event(&self.state, &event).await.unwrap();
    }

    async fn command(&self, body: Value) -> (StatusCode, Value) {
        let (status, _, answer) = command_triplet(&self.state, RUN, &body.to_string()).await;
        (status, serde_json::from_str(&answer).unwrap())
    }

    /// `reopen_run`, which must be accepted.
    async fn reopen(&self) -> Value {
        let (status, answer) = self.command(json!({ "kind": "reopen_run" })).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer
    }

    async fn run(&self) -> RunState {
        project(&load_events(&self.state.db, RUN).await.unwrap()).unwrap()
    }

    /// The laps of `node`, each with its status.
    async fn laps(&self, node: &str) -> Vec<(i64, NodeStatus)> {
        let run = self.run().await;
        let laps = run.nodes[node].iterations.iter();
        laps.map(|lap| (lap.iter, lap.status.clone())).collect()
    }

    /// Every `node_started` of the log, in order.
    async fn starts(&self) -> Vec<(String, i64)> {
        let events = load_events(&self.state.db, RUN).await.unwrap();
        let started = events.iter().filter(|e| e.kind == EventKind::NodeStarted);
        started
            .map(|e| (e.node_id.clone().unwrap(), e.iter.unwrap()))
            .collect()
    }
}

fn spawned(laps: &[(&str, i64)]) -> Value {
    let laps: Vec<Value> = laps
        .iter()
        .map(|(node, iter)| json!({ "node_id": node, "iter": iter }))
        .collect();
    json!({ "ok": true, "run_status": "running", "spawned": laps })
}

use EventKind::{
    NodeAwaitingUser as Asks, NodeCompleted as Done, NodeInterrupted as Died, NodeStarted as Up,
    NodeStopped,
};

/// The Run of a loop whose lap 2 was opened by `c`.
async fn loop_at_lap_2(lap_2: &[(EventKind, &str, i64)]) -> Parked {
    let lap_1 = [(Up, "w", 1), (Done, "w", 1), (Up, "c", 1), (Done, "c", 1)];
    let parked = Parked::new(&yaml(&["w", "c"], LOOP), &lap_1).await;
    parked
        .run_event(
            EventKind::LoopIterStarted,
            json!({ "loop_node_id": "turn", "iter": 2, "max_iter": 5 }),
        )
        .await;
    parked.log(lap_2).await;
    parked
}

#[tokio::test]
async fn a_loop_member_dead_at_lap_2_starts_again_at_lap_2() {
    let entry = loop_at_lap_2(&[(Up, "w", 2), (Died, "w", 2)]).await;
    assert_eq!(entry.reopen().await, spawned(&[("w", 2)]));
    let both = [(1, NodeStatus::Completed), (2, NodeStatus::Running)];
    assert_eq!(entry.laps("w").await, both);

    let second = loop_at_lap_2(&[(Up, "w", 2), (Done, "w", 2), (Up, "c", 2), (Died, "c", 2)]).await;
    assert_eq!(second.reopen().await, spawned(&[("c", 2)]));
    assert_eq!(second.laps("c").await, both);
    assert_eq!(second.run().await.status, RunStatus::Running);
}

/// A collection of three whose first lap is done.
async fn collection(rest: &[(EventKind, &str, i64)]) -> Parked {
    let parked = Parked::new(
        &yaml(&["plan", "fan"], FAN_OUT),
        &[(Up, "plan", 1), (Done, "plan", 1)],
    )
    .await;
    parked
        .run_event(
            EventKind::CollectionStarted,
            json!({ "region_id": "items", "entry": "fan", "members": ["fan"], "total_items": 3 }),
        )
        .await;
    let laps = [
        (Up, "fan", 1),
        (Up, "fan", 2),
        (Up, "fan", 3),
        (Done, "fan", 1),
    ];
    parked.log(&laps).await;
    parked.log(rest).await;
    parked
}

#[tokio::test]
async fn the_dead_laps_of_a_collection_start_again_and_only_them() {
    use NodeStatus::{Completed, Running};
    let two_dead = collection(&[(Died, "fan", 3), (Died, "fan", 2)]).await;
    assert_eq!(two_dead.reopen().await, spawned(&[("fan", 2), ("fan", 3)]));
    let laps = [(1, Completed), (2, Running), (3, Running)];
    assert_eq!(two_dead.laps("fan").await, laps);

    let one_live = collection(&[(Died, "fan", 3)]).await;
    let before = one_live.starts().await.len();
    assert_eq!(one_live.reopen().await, spawned(&[("fan", 3)]));
    assert_eq!(one_live.laps("fan").await, laps);
    let starts = one_live.starts().await;
    assert_eq!(starts[before..], [("fan".to_string(), 3)], "lap 2 lives on");
}

#[tokio::test]
async fn a_reopen_leaves_the_live_and_the_waiting_neighbours_alone() {
    for (b, status) in [(Up, NodeStatus::Running), (Asks, NodeStatus::AwaitingUser)] {
        let mut log = vec![(Up, "a", 1), (Up, "b", 1)];
        if b != Up {
            log.push((b, "b", 1));
        }
        log.push((Died, "a", 1));
        let parked = Parked::new(&yaml(&["a", "b"], PAIR), &log).await;
        let session = pdo_session::domain::names::node_session_name(RUN, "b", 1);
        let dir = parked.state.repo_root.clone();
        parked
            .tmux
            .new_session(&session, &dir, "exec sleep 60", None)
            .unwrap();

        // `a` runs again, and the Run still asks for its user while `b` does.
        let mut expected = spawned(&[("a", 1)]);
        expected["run_status"] = json!(status);
        assert_eq!(parked.reopen().await, expected);
        assert_eq!(parked.run().await.nodes["b"].status, status);
        assert!(parked.tmux.session_exists(&session), "b keeps its session");
        parked.tmux.kill(&session);
    }
}

/// The projection does not drop a dead neighbour: only the reopen of the whole
/// Run starts them all.
#[tokio::test]
async fn recovering_or_restarting_one_dead_node_keeps_the_other_in_sight() {
    for kind in ["recover_node", "restart_node"] {
        let log = [(Up, "a", 1), (Up, "b", 1), (Died, "a", 1), (Died, "b", 1)];
        let parked = Parked::new(&yaml(&["a", "b"], PAIR), &log).await;
        let command = json!({ "kind": kind, "node_id": "a", "iter": 1 });
        let (status, answer) = parked.command(command).await;
        assert_eq!(status, StatusCode::OK, "{kind}: {answer}");
        let run = parked.run().await;
        assert_eq!(run.nodes["a"].status, NodeStatus::Running, "{kind}");
        assert_eq!(run.nodes["b"].status, NodeStatus::Interrupted, "{kind}");
        assert_eq!(run.status, RunStatus::AwaitingUser, "{kind}");

        assert_eq!(parked.reopen().await, spawned(&[("b", 1)]), "{kind}");
    }
}

#[tokio::test]
async fn a_run_whose_earlier_reopen_did_nothing_can_be_reopened() {
    let log = [(Up, "a", 1), (Died, "a", 1)];
    let parked = Parked::new(&yaml(&["a"], ONE), &log).await;
    parked
        .run_event(EventKind::CommandIssued, json!({ "command": "reopen_run" }))
        .await;
    let run = parked.run().await;
    assert_eq!(run.status, RunStatus::AwaitingUser);
    assert_eq!(run.nodes["a"].status, NodeStatus::Interrupted);

    assert_eq!(parked.reopen().await, spawned(&[("a", 1)]));
}

/// `start → a → end`.
const ONE: &str = r#"
  - { source: { node: start, port: user_prompt }, target: { node: a, port: in } }
  - { source: { node: a, port: out }, target: { node: end, port: result } }
"#;

#[tokio::test]
async fn the_session_an_interruption_left_alive_is_replaced() {
    let log = [(Up, "a", 1), (Died, "a", 1)];
    let parked = Parked::new(&yaml(&["a"], ONE), &log).await;
    let session = pdo_session::domain::names::node_session_name(RUN, "a", 1);
    let dir = parked.state.repo_root.clone();
    parked
        .tmux
        .new_session(&session, &dir, "exec sleep 60", None)
        .unwrap();
    assert!(parked.tmux.session_exists(&session));

    assert_eq!(parked.reopen().await, spawned(&[("a", 1)]));

    // The new session runs `true` and ends at once; the old one slept on.
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    while parked.tmux.session_exists(&session) {
        assert!(tokio::time::Instant::now() < deadline, "the old one lives");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn at_the_session_cap_the_dead_node_waits_and_the_answer_says_so() {
    let log = [(Up, "a", 1), (Died, "a", 1)];
    let parked = Parked::new(&yaml(&["a"], ONE), &log).await;
    saturate_session_cap(&parked.state).await;

    let answer = parked.reopen().await;
    assert_eq!(answer["run_status"], "running", "{answer}");
    assert_eq!(answer.get("noop"), None, "{answer}");
    let reason = answer["reason"].as_str().unwrap();
    assert!(
        reason.contains("'a' iter 1 throttled into waiting"),
        "{answer}"
    );
    let run = parked.run().await;
    assert_eq!(run.nodes["a"].status, NodeStatus::Waiting);
    assert_eq!(run.status, RunStatus::Running);
    assert_eq!(parked.starts().await.len(), 1, "nothing started");
}

/// The laps of `w` started so far, in order.
async fn laps_started_of_w(parked: &Parked) -> Vec<i64> {
    let starts = parked.starts().await;
    let of_w = starts.iter().filter(|(node, _)| node == "w");
    of_w.map(|(_, iter)| *iter).collect()
}

/// The launch of lap 2 failed before the lap opened (no `node_started`): the
/// node stays at lap 2, which starts. Lap 1 is done and does not run again.
#[tokio::test]
async fn a_lap_whose_launch_failed_starts_and_the_one_before_is_not_played_again() {
    let parked = loop_at_lap_2(&[(Died, "w", 2)]).await;
    assert_eq!(parked.run().await.nodes["w"].iter, 2);
    assert_eq!(parked.reopen().await, spawned(&[("w", 2)]));
    assert_eq!(laps_started_of_w(&parked).await, [1, 2]);
}

/// Restart, Recover and Start on the lap the node shows, as the CLI and the page
/// send it.
#[tokio::test]
async fn every_gesture_on_a_node_starts_the_lap_whose_launch_failed() {
    for kind in ["restart_node", "recover_node", "start_node"] {
        let parked = loop_at_lap_2(&[(Died, "w", 2)]).await;
        let shown = parked.run().await.nodes["w"].iter;
        let command = json!({ "kind": kind, "node_id": "w", "iter": shown });
        let (status, answer) = parked.command(command).await;
        assert_eq!(status, StatusCode::OK, "{kind}: {answer}");
        assert_eq!(laps_started_of_w(&parked).await, [1, 2], "{kind}: {answer}");
        let run = parked.run().await;
        assert_eq!(run.nodes["w"].status, NodeStatus::Running, "{kind}");
        assert_eq!(run.status, RunStatus::Running, "{kind}");
    }
}

/// A first launch that failed: Start opens lap 1, not lap 2.
#[tokio::test]
async fn start_opens_lap_1_when_the_first_launch_failed() {
    let parked = Parked::new(&yaml(&["a"], ONE), &[(Died, "a", 1)]).await;
    let command = json!({ "kind": "start_node", "node_id": "a" });
    let (status, answer) = parked.command(command).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(parked.starts().await, [("a".to_string(), 1)]);
}

/// `start → a → end`, `a` stopped by a cancel.
async fn cancelled() -> Parked {
    let log = [(Up, "a", 1), (NodeStopped, "a", 1)];
    let parked = Parked::new(&yaml(&["a"], ONE), &log).await;
    parked
        .run_event(EventKind::RunHalted, json!({ "message": "cancelled" }))
        .await;
    assert_eq!(parked.run().await.status, RunStatus::Halted);
    parked
}

#[tokio::test]
async fn reopening_or_resuming_a_finished_run_names_the_node_it_starts() {
    for kind in ["reopen_run", "resume_run"] {
        let parked = cancelled().await;
        let (status, answer) = parked.command(json!({ "kind": kind })).await;
        assert_eq!(status, StatusCode::OK, "{kind}: {answer}");
        assert_eq!(answer, spawned(&[("a", 1)]), "{kind}");
        assert_eq!(
            parked.run().await.nodes["a"].status,
            NodeStatus::Running,
            "{kind}"
        );
    }
}

/// `start → turn → w → turn → end`, `turn` a legacy `type: loop` node: the tick
/// opens its first lap, no edge does. A launch refuses such a pipeline today:
/// this covers a Run created before.
#[tokio::test]
async fn reopening_a_finished_run_names_the_body_of_the_loop_it_opens() {
    const EDGES: &str = r#"
  - { source: { node: start, port: user_prompt }, target: { node: turn, port: in } }
  - { source: { node: turn, port: body }, target: { node: w, port: in } }
  - { source: { node: w, port: out }, target: { node: turn, port: break } }
  - { source: { node: turn, port: done }, target: { node: end, port: result } }
"#;
    let turn = "nodes:\n  - { id: turn, name: turn, type: loop, max_iter: 3, \
                inputs: [ { name: in }, { name: break } ], \
                outputs: [ { name: body }, { name: done } ] }\n";
    let yaml = yaml(&["w"], EDGES).replacen("nodes:\n", turn, 1);
    let parked = Parked::new(&yaml, &[]).await;
    parked
        .run_event(EventKind::RunHalted, json!({ "message": "cancelled" }))
        .await;
    assert_eq!(parked.reopen().await, spawned(&[("w", 1)]));
    assert_eq!(parked.starts().await, [("w".to_string(), 1)]);
}

#[tokio::test]
async fn reopening_a_finished_run_at_the_session_cap_says_the_node_waits() {
    let parked = cancelled().await;
    saturate_session_cap(&parked.state).await;
    assert_eq!(
        parked.reopen().await,
        json!({
            "ok": true,
            "run_status": "running",
            "reason": "node 'a' iter 1 throttled into waiting (session cap)",
        })
    );
}
