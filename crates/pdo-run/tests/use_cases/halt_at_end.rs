//! A Run halted by an edge into `End` with a `reason:` leaves no node at work
//! behind: what still runs is stopped, on the log and on its Runner. A halt that
//! waited for the started nodes is not lost to a completion (CORE-665).

use std::sync::Arc;
use std::time::Duration;

use pdo_kernel::Actor;
use pdo_run::application::commands::RunCommandRequest;
use pdo_run::application::complete_node::CompleteNode;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::application::scheduler::node_completion::reevaluate_end;
use pdo_run::application::stop_node::StopNode;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use tokio::sync::Notify;

use crate::fakes::*;

/// `gate → end` with a reason, beside `list → item` (a collection over the
/// `topics` of `list`) `→ end`.
pub const GATE_BESIDE_A_COLLECTION: &str = r#"name: gate-beside-a-collection
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gate, name: Gate, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - id: list
    name: List
    type: agent
    isolated_worktree: false
    inputs: [{ name: task }]
    outputs: [{ name: out, frontmatter: { topics: { type: list } } }]
  - { id: item, name: Item, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: gate, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: list, port: task } }
  - { source: { node: list, port: out }, target: { node: item, port: task } }
  - { source: { node: item, port: out }, target: { node: end, port: result } }
  - { source: { node: gate, port: out }, target: { node: end, port: result }, reason: "gate says stop" }
loops:
  - { id: fan, kind: collection, over: topics, members: [item] }
"#;

pub const TWO_TOPICS: &str = "---\ntopics: [one, two]\n---\n";

pub async fn complete(w: &World, node_id: &str, output: &str) {
    complete_lap(w, node_id, 1, output).await;
}

pub async fn complete_lap(w: &World, node_id: &str, iter: i64, output: &str) {
    let dir = worktree(w, "r1").join(format!(".pdo/artifacts/{node_id}/iter-{iter}/out"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("output.md"), output).unwrap();
    let answer = w
        .runs
        .complete_node(
            &Actor::LocalOperator,
            CompleteNode {
                run_id: "r1".into(),
                node_id: node_id.into(),
                iter,
                auto: false,
            },
        )
        .await;
    assert_eq!(answer.status(), 200, "{node_id} lap {iter} completes");
}

/// Hold the events of this `kind` (of this `node_id` and `iter`) on their way
/// into the log: each waits for one `notify_one`.
pub fn hold(w: &World, kind: EventKind, lap: Option<(&str, i64)>) -> Arc<Notify> {
    let released = Arc::new(Notify::new());
    let lap = lap.map(|(node_id, iter)| (node_id.to_string(), iter));
    *w.store.held.lock().unwrap() = Some((kind, lap, released.clone()));
    released
}

fn assert_halted_with_nothing_live(w: &World) {
    let run = state(w, "r1");
    assert_eq!(run.status, RunStatus::Halted, "{:?}", kinds(w, "r1"));
    assert_eq!(run.failure_reason.as_deref(), Some("gate says stop"));
    assert_eq!(kinds(w, "r1").last(), Some(&EventKind::RunHalted));
    assert!(
        w.tmux.live.lock().unwrap().is_empty(),
        "sessions left: {:?}",
        w.tmux.live.lock().unwrap()
    );
}

#[tokio::test]
async fn a_halt_stops_the_sibling_at_work_and_says_why() {
    let w = world();
    seed_frozen(&w, "r1", GATE_BESIDE_A_COLLECTION).await;
    advance_run(&w.runs, "r1").await;
    assert_eq!(state(&w, "r1").nodes["list"].status, NodeStatus::Running);

    complete(&w, "gate", "done\n").await;
    eventually(&w, "r1", "the Run halts", |k| {
        k.contains(&EventKind::RunHalted)
    })
    .await;
    settle().await;

    assert_halted_with_nothing_live(&w);
    let run = state(&w, "r1");
    assert_eq!(run.nodes["gate"].status, NodeStatus::Completed);
    assert_eq!(run.nodes["list"].status, NodeStatus::Stopped);
    assert_eq!(
        run.nodes["list"].failure_reason.as_deref(),
        Some("the Run halted while this node was at work"),
        "the user stopped nothing"
    );
}

#[tokio::test]
async fn a_halt_stops_every_lap_of_a_collection_at_work() {
    let w = world();
    seed_frozen(&w, "r1", GATE_BESIDE_A_COLLECTION).await;
    advance_run(&w.runs, "r1").await;
    complete(&w, "list", TWO_TOPICS).await;
    eventually(&w, "r1", "both laps start", |k| {
        k.iter().filter(|k| **k == EventKind::NodeStarted).count() == 4
    })
    .await;
    settle().await;

    complete(&w, "gate", "done\n").await;
    eventually(&w, "r1", "the Run halts", |k| {
        k.contains(&EventKind::RunHalted)
    })
    .await;
    settle().await;

    assert_halted_with_nothing_live(&w);
    let laps: Vec<_> = state(&w, "r1").nodes["item"]
        .iterations
        .iter()
        .map(|lap| (lap.iter, lap.status.clone()))
        .collect();
    assert_eq!(
        laps,
        vec![(1, NodeStatus::Stopped), (2, NodeStatus::Stopped)]
    );
}

/// The halt comes while lap 2 is being launched, its start not in the log yet:
/// the halt waits for it, then stops it like the others.
#[tokio::test]
async fn a_halt_stops_the_lap_whose_launch_is_under_way() {
    let w = world();
    let launch = hold(&w, EventKind::NodeStarted, Some(("item", 2)));
    seed_frozen(&w, "r1", GATE_BESIDE_A_COLLECTION).await;
    advance_run(&w.runs, "r1").await;
    complete(&w, "list", TWO_TOPICS).await;
    eventually(&w, "r1", "lap 1 starts", |k| {
        k.iter().filter(|k| **k == EventKind::NodeStarted).count() == 3
    })
    .await;
    settle().await;

    complete(&w, "gate", "done\n").await;
    settle().await;
    launch.notify_one();
    eventually(&w, "r1", "the Run halts", |k| {
        k.contains(&EventKind::RunHalted)
    })
    .await;
    settle().await;

    assert_halted_with_nothing_live(&w);
    let laps: Vec<_> = state(&w, "r1").nodes["item"]
        .iterations
        .iter()
        .map(|lap| (lap.iter, lap.status.clone()))
        .collect();
    assert_eq!(
        laps,
        vec![(1, NodeStatus::Stopped), (2, NodeStatus::Stopped)]
    );
}

/// Two passes find the end of the Run at once: the halt of `gate`, on its way
/// into the log, and the evaluation another completion makes. One halt.
#[tokio::test]
async fn two_passes_that_end_the_run_at_once_write_one_halt() {
    let w = world();
    let halt = hold(&w, EventKind::RunHalted, None);
    seed_frozen(&w, "r1", GATE_BESIDE_A_NODE).await;
    advance_run(&w.runs, "r1").await;

    complete(&w, "gate", "done\n").await;
    settle().await;
    let runs = w.runs.clone();
    let other_pass = tokio::spawn(async move { reevaluate_end(&runs, "r1").await });
    for _ in 0..2 {
        settle().await;
        halt.notify_one();
    }
    other_pass.await.unwrap();
    settle().await;

    assert_halted_with_nothing_live(&w);
    assert_eq!(ends(&w), vec![EventKind::RunHalted]);
}

/// `slow` completes while the halt of `gate` is stopping it: the Run ends once,
/// on the end written first.
#[tokio::test]
async fn a_completion_and_a_halt_at_once_end_the_run_once() {
    let w = world();
    let stop = hold(&w, EventKind::NodeStopped, Some(("slow", 1)));
    seed_frozen(&w, "r1", GATE_BESIDE_A_NODE).await;
    advance_run(&w.runs, "r1").await;

    complete(&w, "gate", "done\n").await;
    settle().await;
    complete(&w, "slow", "done\n").await;
    settle().await;
    stop.notify_one();
    settle().await;

    assert_eq!(ends(&w).len(), 1, "{:?}", kinds(&w, "r1"));
}

/// `gate` ends the Run while a Retry of `slow` is resetting it: the halt waits
/// for the end of the Retry, then stops the lap the Retry started.
#[tokio::test]
async fn a_halt_during_a_retry_stops_the_lap_the_retry_started() {
    let w = world();
    seed_frozen(&w, "r1", GATE_BESIDE_A_NODE).await;
    advance_run(&w.runs, "r1").await;
    let resetting = Arc::new(Pause {
        kind: EventKind::NodeStopped,
        reached: Default::default(),
        go: Default::default(),
    });
    *w.store.pause.lock().unwrap() = Some(resetting.clone());
    let runs = w.runs.clone();
    let retry = tokio::spawn(async move {
        let command = RetryNode {
            run_id: "r1".into(),
            node_id: "slow".into(),
            iter: None,
        };
        let answer = runs.retry_node(&Actor::LocalOperator, command).await;
        answer.status().as_u16()
    });
    tokio::time::timeout(Duration::from_secs(10), resetting.reached.notified())
        .await
        .expect("the Retry stops `slow`");

    complete(&w, "gate", "done\n").await;
    settle().await;
    assert!(ends(&w).is_empty(), "{:?}", kinds(&w, "r1"));
    resetting.go.notify_one();
    assert_eq!(retry.await.unwrap(), 200);
    eventually(&w, "r1", "the Run halts", |k| {
        k.contains(&EventKind::RunHalted)
    })
    .await;
    settle().await;

    assert_halted_with_nothing_live(&w);
    assert_eq!(ends(&w), vec![EventKind::RunHalted]);
    let slow = &state(&w, "r1").nodes["slow"];
    assert_eq!((slow.iter, &slow.status), (2, &NodeStatus::Stopped));
    assert_eq!(
        slow.failure_reason.as_deref(),
        Some("the Run halted while this node was at work")
    );
}

/// The ends the log holds, in order.
pub fn ends(w: &World) -> Vec<EventKind> {
    kinds(w, "r1")
        .into_iter()
        .filter(|k| {
            matches!(
                k,
                EventKind::RunHalted
                    | EventKind::RunCompleted
                    | EventKind::RunFailed
                    | EventKind::RunSkipped
            )
        })
        .collect()
}

/// A Run is cancelled while lap 2 is being launched: that lap is stopped too.
#[tokio::test]
async fn a_cancel_stops_the_lap_whose_launch_is_under_way() {
    let w = world();
    let launch = hold(&w, EventKind::NodeStarted, Some(("item", 2)));
    seed_frozen(&w, "r1", GATE_BESIDE_A_COLLECTION).await;
    advance_run(&w.runs, "r1").await;
    complete(&w, "list", TWO_TOPICS).await;
    settle().await;

    let request: RunCommandRequest =
        serde_json::from_value(serde_json::json!({ "kind": "cancel_run" })).unwrap();
    let cancel = w
        .runs
        .run_command(&Actor::LocalOperator, "r1".into(), request);
    let (answer, ()) = tokio::join!(cancel, async {
        settle().await;
        launch.notify_one();
    });
    assert_eq!(answer.status(), 200);
    settle().await;

    let run = state(&w, "r1");
    assert_eq!(run.status, RunStatus::Halted);
    assert!(
        run.nodes["item"]
            .iterations
            .iter()
            .all(|lap| lap.status == NodeStatus::Stopped),
        "{:?}",
        kinds(&w, "r1")
    );
    assert!(w.tmux.live.lock().unwrap().is_empty());
}

/// `yaml` with « Attente des nœuds lancés ».
pub fn waiting(yaml: &str) -> String {
    yaml.replacen(
        "version: \"1.0\"\n",
        "version: \"1.0\"\nwait_for_started_nodes: true\n",
        1,
    )
}

/// `gate → end` with a reason, beside `slow → end` without one.
pub const GATE_BESIDE_A_NODE: &str = r#"name: gate-beside-a-node
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gate, name: Gate, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: slow, name: Slow, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: gate, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: slow, port: task } }
  - { source: { node: slow, port: out }, target: { node: end, port: result } }
  - { source: { node: gate, port: out }, target: { node: end, port: result }, reason: "gate says stop" }
"#;

/// `gate → end` with a reason, beside `list → item`, `item` looping on itself
/// until its `verdict` is `PASS`, then `→ end`.
const GATE_BESIDE_A_LOOP: &str = r#"name: gate-beside-a-loop
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gate, name: Gate, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: list, name: List, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: item, name: Item, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: gate, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: list, port: task } }
  - { source: { node: list, port: out }, target: { node: item, port: task } }
  - { source: { node: item, port: out }, target: { node: item, port: task }, when: { verdict: { eq: FAIL } } }
  - { source: { node: item, port: out }, target: { node: end, port: result }, when: { verdict: { eq: PASS } } }
  - { source: { node: gate, port: out }, target: { node: end, port: result }, reason: "gate says stop" }
loops:
  - { id: laps, kind: bounded, members: [item], max_iter: 2 }
"#;

/// The Run waits for its started nodes, and the last of them reaches `End`
/// without a reason: by its own edge, by a collection's barrier once every lap
/// is done, or by the edge that leaves a bounded loop. The reason deferred
/// meanwhile still ends it.
#[tokio::test]
async fn a_deferred_halt_is_not_lost_to_the_last_node_reaching_end() {
    for (yaml, last_nodes) in [
        (GATE_BESIDE_A_NODE, vec![("slow", 1, "done\n")]),
        (
            GATE_BESIDE_A_COLLECTION,
            vec![
                ("list", 1, TWO_TOPICS),
                ("item", 1, "done\n"),
                ("item", 2, "done\n"),
            ],
        ),
        (
            GATE_BESIDE_A_LOOP,
            vec![
                ("list", 1, "done\n"),
                ("item", 1, "---\nverdict: FAIL\n---\n"),
                ("item", 2, "---\nverdict: PASS\n---\n"),
            ],
        ),
    ] {
        let w = world();
        seed_frozen(&w, "r1", &waiting(yaml)).await;
        advance_run(&w.runs, "r1").await;

        complete(&w, "gate", "done\n").await;
        settle().await;
        for (node_id, lap, output) in last_nodes {
            assert_eq!(
                state(&w, "r1").status,
                RunStatus::Running,
                "waits for {node_id} lap {lap}: {:?}",
                kinds(&w, "r1")
            );
            assert_eq!(
                state(&w, "r1").waiting_for_started_nodes,
                None,
                "not past End: {node_id} lap {lap} still leads there"
            );
            complete_lap(&w, node_id, lap, output).await;
            settle().await;
        }

        assert_halted_with_nothing_live(&w);
        assert!(!kinds(&w, "r1").contains(&EventKind::RunCompleted));
    }
}

/// `list → item` (a collection) `→ end`, beside `slow`, which leads nowhere.
const COLLECTION_BESIDE_A_NODE: &str = r#"name: collection-beside-a-node
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: slow, name: Slow, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - id: list
    name: List
    type: agent
    isolated_worktree: false
    inputs: [{ name: task }]
    outputs: [{ name: out, frontmatter: { topics: { type: list } } }]
  - { id: item, name: Item, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: slow, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: list, port: task } }
  - { source: { node: list, port: out }, target: { node: item, port: task } }
  - { source: { node: item, port: out }, target: { node: end, port: result } }
loops:
  - { id: fan, kind: collection, over: topics, members: [item] }
"#;

/// The collection reaches `End` while another node works: one beside it, or
/// the one its own barrier launches (`slow`, fed by `item`). The Run waits for
/// it, then completes, once.
#[tokio::test]
async fn a_collection_that_reached_end_first_completes_the_run_after_the_last_node() {
    let two_laps = vec![
        ("list", 1, TWO_TOPICS),
        ("item", 1, "done\n"),
        ("item", 2, "done\n"),
    ];
    let after_the_collection = COLLECTION_BESIDE_A_NODE.replace(
        "source: { node: start, port: user_prompt }, target: { node: slow",
        "source: { node: item, port: out }, target: { node: slow",
    );
    for (case, yaml, before) in [
        ("beside it", COLLECTION_BESIDE_A_NODE, two_laps.clone()),
        (
            "beside it, no item",
            COLLECTION_BESIDE_A_NODE,
            vec![("list", 1, "---\ntopics: []\n---\n")],
        ),
        ("launched by its barrier", &after_the_collection, two_laps),
    ] {
        let w = world();
        seed_frozen(&w, "r1", &waiting(yaml)).await;
        advance_run(&w.runs, "r1").await;
        for (node_id, lap, output) in before {
            complete_lap(&w, node_id, lap, output).await;
            settle().await;
        }
        let run = state(&w, "r1");
        assert_eq!(
            run.status,
            RunStatus::Running,
            "{case}: {:?}",
            kinds(&w, "r1")
        );
        assert_eq!(run.nodes["slow"].status, NodeStatus::Running, "{case}");
        if run.nodes.contains_key("item") {
            assert_eq!(run.waiting_for_started_nodes, Some(1), "{case}");
        }

        complete(&w, "slow", "done\n").await;
        settle().await;

        let log = kinds(&w, "r1");
        assert_eq!(
            state(&w, "r1").status,
            RunStatus::Completed,
            "{case}: {log:?}"
        );
        let ends = log
            .iter()
            .filter(|k| **k == EventKind::RunCompleted)
            .count();
        assert_eq!(ends, 1, "{case}: {log:?}");
    }
}

/// `list → laps` (a legacy `loop` node over `item`), its `done` port wired to
/// `end` and to `after`.
const LOOP_NODE_BEFORE_A_NODE: &str = r#"name: loop-node-before-a-node
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: list, name: List, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: laps, name: Laps, type: loop, max_iter: 1, inputs: [{ name: in }, { name: break }], outputs: [{ name: body }, { name: done }] }
  - { id: item, name: Item, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: after, name: After, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: list, port: task } }
  - { source: { node: list, port: out }, target: { node: laps, port: in } }
  - { source: { node: laps, port: body }, target: { node: item, port: task } }
  - { source: { node: item, port: out }, target: { node: laps, port: break } }
  - { source: { node: laps, port: done }, target: { node: end, port: result } }
  - { source: { node: laps, port: done }, target: { node: after, port: task } }
"#;

/// A legacy loop reaches `End` and launches `after`: the Run waits for
/// `after`, then completes, once, whether `after` ends well or is stopped.
/// A launch refuses such a pipeline today: this covers a Run already in
/// progress, which goes on.
#[tokio::test]
async fn a_legacy_loop_that_reached_end_first_completes_the_run_after_the_last_node() {
    let after_to_end = format!(
        "{LOOP_NODE_BEFORE_A_NODE}  - {{ source: {{ node: after, port: out }}, target: {{ node: end, port: result }} }}\n"
    );
    for (yaml, stopped) in [
        (LOOP_NODE_BEFORE_A_NODE, false),
        (&after_to_end, false),
        (LOOP_NODE_BEFORE_A_NODE, true),
    ] {
        let w = world();
        seed_frozen(&w, "r1", &waiting(yaml)).await;
        advance_run(&w.runs, "r1").await;
        for node_id in ["list", "item"] {
            complete(&w, node_id, "done\n").await;
            settle().await;
        }
        let run = state(&w, "r1");
        assert_eq!(run.status, RunStatus::Running, "{:?}", kinds(&w, "r1"));
        assert_eq!(run.nodes["after"].status, NodeStatus::Running);

        if stopped {
            let stop = StopNode {
                run_id: "r1".into(),
                node_id: "after".into(),
            };
            let answer = w.runs.stop_node(&Actor::LocalOperator, stop).await;
            assert_eq!(answer.status(), 200);
        } else {
            complete(&w, "after", "done\n").await;
        }
        settle().await;

        let log = kinds(&w, "r1");
        assert_eq!(state(&w, "r1").status, RunStatus::Completed, "{log:?}");
        assert_eq!(ends(&w), vec![EventKind::RunCompleted], "{log:?}");
    }
}

/// `build -> check` in a loop of 2 laps that `check` closes, left by
/// `build -> end`, beside `slow`, which leads nowhere.
const LOOP_BESIDE_A_NODE: &str = r#"name: loop-beside-a-node
version: "1.0"
wait_for_started_nodes: true
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: build, name: Build, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: check, name: Check, type: agent, isolated_worktree: false, inputs: [{ name: in }], outputs: [{ name: out }] }
  - { id: slow, name: Slow, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: publish, name: Publish, type: agent, isolated_worktree: false, inputs: [{ name: in }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
loops:
  - { id: work_loop, kind: bounded, members: [build, check], max_iter: 2 }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: build, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: slow, port: task } }
  - { source: { node: build, port: out }, target: { node: check, port: in } }
  - { source: { node: check, port: out }, target: { node: build, port: task }, when: { verdict: { eq: FAIL } } }
"#;
const LOOP_EXIT: &str = "  - { source: { node: build, port: out }, target: { node: end, port: result }, when: { verdict: { eq: FAIL }, iter: { gte: 2 } } }\n";
const LOOP_EXIT_WITH_A_REASON: &str = "  - { source: { node: build, port: out }, target: { node: end, port: result }, when: { verdict: { eq: FAIL }, iter: { gte: 2 } }, reason: \"{node-id} gave up at lap {iter}: {verdict}\" }\n";
const SLOW_TO_END: &str =
    "  - { source: { node: slow, port: out }, target: { node: end, port: result } }\n";
const PUBLISH_ON_PASS: &str = "  - { source: { node: check, port: out }, target: { node: publish, port: in }, when: { verdict: { eq: PASS } } }\n  - { source: { node: publish, port: out }, target: { node: end, port: result } }\n";

/// Launch [`LOOP_BESIDE_A_NODE`] with these edges more, and play its two laps:
/// the loop has left, `slow` still works.
async fn left_loop(edges: &[&str]) -> World {
    let w = world();
    let mut yaml = format!("{LOOP_BESIDE_A_NODE}{}", edges.concat());
    if !edges.contains(&PUBLISH_ON_PASS) {
        yaml = yaml
            .lines()
            .filter(|l| !l.contains("id: publish"))
            .map(|l| format!("{l}\n"))
            .collect();
    }
    seed_frozen(&w, "r1", &yaml).await;
    advance_run(&w.runs, "r1").await;
    for lap in [1, 2] {
        complete_lap(&w, "build", lap, "done\n").await;
        settle().await;
        complete_lap(&w, "check", lap, "---\nverdict: FAIL\n---\n").await;
        settle().await;
    }
    let log = kinds(&w, "r1");
    assert_eq!(state(&w, "r1").status, RunStatus::Running, "{log:?}");
    w
}

fn assert_gave_up(w: &World) {
    let (run, log) = (state(w, "r1"), kinds(w, "r1"));
    assert_eq!(run.status, RunStatus::Halted, "{log:?}");
    assert_eq!(
        run.failure_reason.as_deref(),
        Some("build gave up at lap 2: FAIL")
    );
    assert_eq!(ends(w), vec![EventKind::RunHalted], "{log:?}");
    assert!(!log.contains(&EventKind::RunInterrupted), "{log:?}");
}

/// The loop leaves by another member than the one that closes the lap while
/// `slow` works: once `slow` is done, the Run ends as the loop left it,
/// whether `slow` leads to `End` or nowhere (CORE-669).
#[tokio::test]
async fn the_exit_of_a_loop_is_not_forgotten_while_another_node_works() {
    for more in ["", SLOW_TO_END] {
        let w = left_loop(&[LOOP_EXIT_WITH_A_REASON, more]).await;
        complete(&w, "slow", "done\n").await;
        settle().await;
        assert_gave_up(&w);

        let w = left_loop(&[LOOP_EXIT, more]).await;
        complete(&w, "slow", "done\n").await;
        settle().await;
        let log = kinds(&w, "r1");
        assert_eq!(state(&w, "r1").status, RunStatus::Completed, "{log:?}");
        assert_eq!(ends(&w), vec![EventKind::RunCompleted], "{log:?}");
        assert!(!log.contains(&EventKind::RunInterrupted), "{log:?}");
    }
}

/// `publish`, the way to `End` of a loop that passes, is pruned while `slow`
/// works: the Run is not parked, the loop left by its other exit.
#[tokio::test]
async fn pruning_the_other_exit_of_a_loop_does_not_park_the_run() {
    let w = left_loop(&[LOOP_EXIT_WITH_A_REASON, PUBLISH_ON_PASS]).await;
    assert!(state(&w, "r1").is_pruned("publish"));
    complete(&w, "slow", "done\n").await;
    settle().await;
    assert_gave_up(&w);
}

/// `slow` ends by a gesture of the user, stopped or marked done, rather than by
/// its own completion: the Run halts on the reason of the loop all the same.
#[tokio::test]
async fn a_loop_exit_ends_the_run_once_the_last_node_is_stopped_or_marked_done() {
    let w = left_loop(&[LOOP_EXIT_WITH_A_REASON]).await;
    let stop = StopNode {
        run_id: "r1".into(),
        node_id: "slow".into(),
    };
    let answer = w.runs.stop_node(&Actor::LocalOperator, stop).await;
    assert_eq!(answer.status(), 200);
    settle().await;
    assert_gave_up(&w);

    let w = left_loop(&[LOOP_EXIT_WITH_A_REASON]).await;
    let dir = worktree(&w, "r1").join(".pdo/artifacts/slow/iter-1/out");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("output.md"), "done\n").unwrap();
    let mark = serde_json::json!({ "kind": "mark_node_done", "node_id": "slow", "iter": 1 });
    let request: RunCommandRequest = serde_json::from_value(mark).unwrap();
    let answer = w
        .runs
        .run_command(&Actor::LocalOperator, "r1".into(), request)
        .await;
    assert_eq!(answer.status(), 200);
    settle().await;
    assert_gave_up(&w);
}

/// `a → b → c → end` when `a` says pass, else `a → end` with a reason
/// (CORE-667).
const REFUSED_BRANCH: &str = r#"name: refused-branch
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: a, name: A, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: b, name: B, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: c, name: C, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: a, port: task } }
  - { source: { node: a, port: out }, target: { node: b, port: task }, when: { verdict: { eq: pass } } }
  - { source: { node: b, port: out }, target: { node: c, port: task } }
  - { source: { node: c, port: out }, target: { node: end, port: result } }
  - { source: { node: a, port: out }, target: { node: end, port: result }, else: true, reason: "a said {verdict}" }
"#;

const SAYS_NO: &str = "---\nverdict: no\n---\n";

/// `REFUSED_BRANCH`, beside `start → slow → d → end`.
fn refused_branch_beside_slow() -> String {
    REFUSED_BRANCH.replace(
        "  - { id: end,",
        "  - { id: slow, name: Slow, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }\n  \
         - { id: d, name: D, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }\n  \
         - { id: end,",
    ) + "  - { source: { node: start, port: user_prompt }, target: { node: slow, port: task } }\n  \
         - { source: { node: slow, port: out }, target: { node: d, port: task } }\n  \
         - { source: { node: d, port: out }, target: { node: end, port: result } }\n"
}

/// The Run `r1` of `yaml`, once `a` said no.
async fn a_says_no(yaml: &str) -> World {
    let w = world();
    seed_frozen(&w, "r1", yaml).await;
    advance_run(&w.runs, "r1").await;
    complete(&w, "a", SAYS_NO).await;
    settle().await;
    w
}

/// Run the command `json` on `r1`: its body, once accepted.
async fn command(w: &World, json: serde_json::Value) -> serde_json::Value {
    let request: RunCommandRequest = serde_json::from_value(json).unwrap();
    let answer = w
        .runs
        .run_command(&Actor::LocalOperator, "r1".into(), request)
        .await;
    let status = answer.status();
    let body = axum::body::to_bytes(answer.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    settle().await;
    serde_json::from_slice(&body).unwrap()
}

fn status(w: &World, node_id: &str) -> Option<NodeStatus> {
    state(w, "r1").node_status(node_id).cloned()
}

fn assert_halted_with_b_and_c_skipped(w: &World) {
    let run = state(w, "r1");
    assert_eq!(run.status, RunStatus::Halted, "{:?}", kinds(w, "r1"));
    assert_eq!(run.failure_reason.as_deref(), Some("a said no"));
    for node_id in ["b", "c"] {
        assert_eq!(status(w, node_id), Some(NodeStatus::Skipped), "{node_id}");
        assert!(run.is_pruned(node_id), "{node_id}");
    }
    assert_eq!(kinds(w, "r1").last(), Some(&EventKind::RunHalted));
}

/// The nodes launched, in order.
fn launched(w: &World) -> Vec<String> {
    w.store
        .events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.kind == EventKind::NodeStarted)
        .filter_map(|e| e.node_id.clone())
        .collect()
}

fn output_of(w: &World, node_id: &str) -> std::path::PathBuf {
    worktree(w, "r1").join(format!(".pdo/artifacts/{node_id}/iter-1/out/output.md"))
}

#[tokio::test]
async fn a_halt_skips_the_branches_not_taken() {
    let w = a_says_no(REFUSED_BRANCH).await;

    assert_halted_with_b_and_c_skipped(&w);
    assert_eq!(launched(&w), vec!["a"]);
}

#[tokio::test]
async fn a_completion_skips_the_same_branches() {
    let w = a_says_no(&REFUSED_BRANCH.replace(", reason: \"a said {verdict}\"", "")).await;

    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    assert_eq!(status(&w, "b"), Some(NodeStatus::Skipped));
    assert_eq!(status(&w, "c"), Some(NodeStatus::Skipped));
}

/// `slow` is cut by the halt: nobody refused `d`, which it feeds.
#[tokio::test]
async fn a_halt_does_not_skip_what_a_stopped_node_feeds() {
    let w = a_says_no(&refused_branch_beside_slow()).await;

    assert_halted_with_b_and_c_skipped(&w);
    assert_eq!(status(&w, "slow"), Some(NodeStatus::Stopped));
    assert_eq!(status(&w, "d"), None);
}

/// `gate → end` with a reason, beside the loop `impl ⇄ rev`, left for `doc` when
/// `rev` says pass.
const GATE_BESIDE_A_REVIEW_LOOP: &str = r#"name: gate-beside-a-review-loop
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gate, name: Gate, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: impl, name: Impl, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: rev, name: Rev, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: doc, name: Doc, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: gate, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: impl, port: task } }
  - { source: { node: impl, port: out }, target: { node: rev, port: task } }
  - { source: { node: impl, port: out }, target: { node: doc, port: task }, when: { verdict: { eq: pass } } }
  - { source: { node: rev, port: out }, target: { node: impl, port: task }, when: { verdict: { eq: fail } } }
  - { source: { node: doc, port: out }, target: { node: end, port: result } }
  - { source: { node: gate, port: out }, target: { node: end, port: result }, reason: "gate says stop" }
loops:
  - { id: review, kind: bounded, max_iter: 3, members: [impl, rev] }
"#;

/// A later lap could still have left the loop for `doc`: the halt cut it.
#[tokio::test]
async fn a_halt_does_not_skip_the_exit_of_a_loop_it_cuts() {
    let w = world();
    seed_frozen(&w, "r1", GATE_BESIDE_A_REVIEW_LOOP).await;
    advance_run(&w.runs, "r1").await;
    complete(&w, "impl", SAYS_NO).await;
    settle().await;
    assert_eq!(status(&w, "rev"), Some(NodeStatus::Running));

    complete(&w, "gate", "done\n").await;
    settle().await;

    assert_halted_with_nothing_live(&w);
    assert_eq!(status(&w, "rev"), Some(NodeStatus::Stopped));
    assert_eq!(status(&w, "doc"), None);
}

#[tokio::test]
async fn a_route_forced_on_a_halted_run_launches_the_branch_it_had_skipped() {
    let w = a_says_no(REFUSED_BRANCH).await;
    assert!(output_of(&w, "b").exists(), "the skip left an output");

    let answer = command(
        &w,
        serde_json::json!({ "kind": "force_route", "from": "a", "target": "b" }),
    )
    .await;

    assert_eq!(answer["spawned"][0]["node_id"], "b", "{answer}");
    assert_eq!(answer["spawned"][0]["iter"], 1, "{answer}");
    assert_eq!(status(&w, "b"), Some(NodeStatus::Running));
    assert!(!output_of(&w, "b").exists(), "the output of the skip");
}

/// Another pass prunes the Run, as the one that follows the completion of `a`
/// does, while `b` is on its way: it takes no branch the route leads to.
#[tokio::test]
async fn a_pruning_while_the_forced_branch_is_launched_does_not_skip_it_again() {
    let w = a_says_no(REFUSED_BRANCH).await;
    let released = hold(&w, EventKind::NodeStarted, Some(("b", 1)));

    let force = command(
        &w,
        serde_json::json!({ "kind": "force_route", "from": "a", "target": "b" }),
    );
    let pruning = async {
        settle().await;
        assert_eq!(status(&w, "b"), None, "on its way");
        let (_, ()) = tokio::join!(advance_run(&w.runs, "r1"), async {
            settle().await;
            assert_eq!(status(&w, "b"), None, "not skipped");
            assert_eq!(status(&w, "c"), None, "not skipped");
            *w.store.held.lock().unwrap() = None;
            released.notify_waiters();
        });
    };
    tokio::join!(force, pruning);

    complete(&w, "b", "done\n").await;
    settle().await;
    complete(&w, "c", "done\n").await;
    settle().await;

    assert_eq!(launched(&w), vec!["a", "b", "c"]);
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

/// `b` ran on a route forced from `a`, then a Retry of `k`, which feeds it too,
/// reset it: it runs again whatever `k` says, the route still holds.
#[tokio::test]
async fn the_target_of_a_forced_route_reset_by_a_retry_runs_again() {
    let yaml = REFUSED_BRANCH.replace(
        "  - { id: end,",
        "  - { id: k, name: K, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }\n  \
         - { id: end,",
    ) + "  - { source: { node: start, port: user_prompt }, target: { node: k, port: task } }\n  \
         - { source: { node: k, port: out }, target: { node: b, port: more }, when: { verdict: { eq: pass } } }\n";
    let yaml = yaml.replace(
        "  - { source: { node: a, port: out }, target: { node: end, port: result }, else: true, reason: \"a said {verdict}\" }\n",
        "",
    );
    let w = a_says_no(&yaml).await;
    command(
        &w,
        serde_json::json!({ "kind": "force_route", "from": "a", "target": "b" }),
    )
    .await;
    for (node_id, output) in [("k", SAYS_NO), ("b", "done\n"), ("c", "done\n")] {
        complete(&w, node_id, output).await;
        settle().await;
    }
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);

    let retry = RetryNode {
        run_id: "r1".into(),
        node_id: "k".into(),
        iter: None,
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
    assert_eq!(answer.status(), 200);
    settle().await;
    assert_eq!(status(&w, "b"), None, "reset with what follows `k`");
    let lap = state(&w, "r1").nodes["k"].iter;
    complete_lap(&w, "k", lap, SAYS_NO).await;
    settle().await;

    assert_eq!(status(&w, "b"), Some(NodeStatus::Running));
    assert_eq!(launched(&w), vec!["a", "k", "b", "c", "k", "b"]);
}

/// The condition is edited so that `a → b` fires, then the Run is re-opened,
/// by either command.
#[tokio::test]
async fn a_halted_run_reopened_on_an_edited_condition_launches_the_branch() {
    for kind in ["reopen_run", "resume_run"] {
        let w = a_says_no(REFUSED_BRANCH).await;
        let frozen = w.repo.path().join(".pdo/runs/r1/pipeline.yaml");
        std::fs::write(frozen, REFUSED_BRANCH.replace("eq: pass", "eq: \"no\"")).unwrap();

        command(&w, serde_json::json!({ "kind": kind })).await;

        assert_eq!(status(&w, "b"), Some(NodeStatus::Running), "{kind}");
        assert_eq!(state(&w, "r1").status, RunStatus::Running, "{kind}");
    }
}

#[tokio::test]
async fn a_halted_run_reopened_unchanged_halts_and_skips_again() {
    let w = a_says_no(REFUSED_BRANCH).await;

    command(&w, serde_json::json!({ "kind": "reopen_run" })).await;

    assert_eq!(ends(&w), vec![EventKind::RunHalted, EventKind::RunHalted]);
    assert_halted_with_b_and_c_skipped(&w);
    assert_eq!(launched(&w), vec!["a"]);
}

#[tokio::test]
async fn a_retry_of_a_node_skipped_by_the_halt_runs_its_branch_to_the_end() {
    let w = a_says_no(REFUSED_BRANCH).await;

    let retry = RetryNode {
        run_id: "r1".into(),
        node_id: "b".into(),
        iter: None,
    };
    let answer = w.runs.retry_node(&Actor::LocalOperator, retry).await;
    assert_eq!(answer.status(), 200);
    settle().await;
    assert_eq!(state(&w, "r1").nodes["b"].iter, 2);
    complete_lap(&w, "b", 2, "done\n").await;
    settle().await;
    assert_eq!(status(&w, "c"), Some(NodeStatus::Running));
    complete(&w, "c", "done\n").await;
    settle().await;

    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

/// The user's artifact is written before the Run re-opens: taking the skip back
/// must not take the artifact with it.
#[tokio::test]
async fn an_artifact_injected_into_a_skipped_node_survives_the_reopen() {
    let w = a_says_no(REFUSED_BRANCH).await;

    command(
        &w,
        serde_json::json!({
            "kind": "inject_artifact",
            "path": "b/iter-1/out/output.md",
            "content": "by hand\n",
        }),
    )
    .await;

    let kept = std::fs::read_to_string(output_of(&w, "b")).unwrap();
    assert_eq!(kept, "by hand\n");
}

/// Same for the inputs a Start overrides.
#[tokio::test]
async fn the_inputs_given_to_a_start_of_a_skipped_node_survive_the_reopen() {
    let w = a_says_no(REFUSED_BRANCH).await;

    command(
        &w,
        serde_json::json!({
            "kind": "start_node",
            "node_id": "b",
            "overrides": { "task": "by hand\n" },
        }),
    )
    .await;

    let b = &state(&w, "r1").nodes["b"];
    assert_eq!((b.iter, &b.status), (2, &NodeStatus::Running));
    let given = worktree(&w, "r1").join(".pdo/artifacts/b/iter-2/__override__/task/output.md");
    assert_eq!(std::fs::read_to_string(given).unwrap(), "by hand\n");
}

#[tokio::test]
async fn two_halts_at_once_skip_each_node_once() {
    let w = world();
    let halt = hold(&w, EventKind::RunHalted, None);
    seed_frozen(&w, "r1", REFUSED_BRANCH).await;
    advance_run(&w.runs, "r1").await;

    complete(&w, "a", SAYS_NO).await;
    settle().await;
    let runs = w.runs.clone();
    let other_pass = tokio::spawn(async move { reevaluate_end(&runs, "r1").await });
    for _ in 0..2 {
        settle().await;
        halt.notify_one();
    }
    other_pass.await.unwrap();
    settle().await;

    assert_halted_with_b_and_c_skipped(&w);
    assert_eq!(ends(&w), vec![EventKind::RunHalted]);
    let completions = kinds(&w, "r1")
        .into_iter()
        .filter(|k| *k == EventKind::NodeCompleted)
        .count();
    assert_eq!(completions, 3, "a, then one skip for b and one for c");
}

#[tokio::test]
async fn a_deferred_halt_skips_the_branches_not_taken() {
    let w = a_says_no(&waiting(&refused_branch_beside_slow())).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Running);

    complete(&w, "slow", "done\n").await;
    settle().await;
    assert_eq!(status(&w, "d"), Some(NodeStatus::Running));
    complete(&w, "d", "done\n").await;
    settle().await;

    assert_halted_with_b_and_c_skipped(&w);
}

/// `a` and `fix` make a loop `a` leaves on its first lap. An output of `fix` may
/// be an earlier lap's, which the reopen cannot tell from the one its skip left
/// (CORE-681): it stays, unlike the one of `c`, in no loop.
#[tokio::test]
async fn a_member_of_a_loop_keeps_its_output_through_the_reopen() {
    let looped = REFUSED_BRANCH.replace(
        "  - { id: end,",
        "  - { id: fix, name: Fix, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }\n  \
         - { id: end,",
    ) + "  - { source: { node: a, port: out }, target: { node: fix, port: task }, when: { verdict: { eq: fail } } }\n  \
         - { source: { node: fix, port: out }, target: { node: a, port: task }, when: { verdict: { eq: fixed } } }\n\
         loops:\n  - { id: review, kind: bounded, max_iter: 3, members: [a, fix] }\n";
    let w = a_says_no(&looped).await;
    assert_halted_with_b_and_c_skipped(&w);
    assert_eq!(status(&w, "fix"), Some(NodeStatus::Skipped));

    command(
        &w,
        serde_json::json!({ "kind": "force_route", "from": "a", "target": "b" }),
    )
    .await;

    assert_eq!(status(&w, "b"), Some(NodeStatus::Running));
    assert!(output_of(&w, "fix").exists());
    assert!(!output_of(&w, "c").exists());
}
