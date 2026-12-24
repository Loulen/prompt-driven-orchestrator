//! A Run halted by an edge into `End` with a `reason:` leaves no node at work
//! behind: what still runs is stopped, on the log and on its Runner. A halt that
//! waited for the started nodes is not lost to a completion (CORE-665).

use pdo_kernel::Actor;
use pdo_run::application::complete_node::CompleteNode;
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::fakes::*;

/// `gate → end` with a reason, beside `list → item` (a collection over the
/// `topics` of `list`) `→ end`.
const GATE_BESIDE_A_COLLECTION: &str = r#"name: gate-beside-a-collection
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

async fn complete(w: &World, node_id: &str, output: &str) {
    let dir = worktree(w, "r1").join(format!(".pdo/artifacts/{node_id}/iter-1/out"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("output.md"), output).unwrap();
    let answer = w
        .runs
        .complete_node(
            &Actor::LocalOperator,
            CompleteNode {
                run_id: "r1".into(),
                node_id: node_id.into(),
                iter: 1,
                auto: false,
            },
        )
        .await;
    assert_eq!(answer.status(), 200, "{node_id} completes");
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
    complete(&w, "list", "---\ntopics: [one, two]\n---\n").await;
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

/// `yaml` with « Attente des nœuds lancés ».
fn waiting(yaml: &str) -> String {
    yaml.replacen(
        "version: \"1.0\"\n",
        "version: \"1.0\"\nwait_for_started_nodes: true\n",
        1,
    )
}

/// `gate → end` with a reason, beside `slow → end` without one.
const GATE_BESIDE_A_NODE: &str = r#"name: gate-beside-a-node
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

/// `gate → end` with a reason, beside a legacy `loop` node over `item`, left on its
/// first lap by `break`, its `done` port wired to `end`.
const GATE_BESIDE_A_LOOP_NODE: &str = r#"name: gate-beside-a-loop-node
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gate, name: Gate, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: list, name: List, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: laps, name: Laps, type: loop, max_iter: 1, inputs: [{ name: in }, { name: break }], outputs: [{ name: body }, { name: done }] }
  - { id: item, name: Item, type: agent, isolated_worktree: false, inputs: [{ name: task }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: gate, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: list, port: task } }
  - { source: { node: list, port: out }, target: { node: laps, port: in } }
  - { source: { node: laps, port: body }, target: { node: item, port: task } }
  - { source: { node: item, port: out }, target: { node: laps, port: break } }
  - { source: { node: laps, port: done }, target: { node: end, port: result } }
  - { source: { node: gate, port: out }, target: { node: end, port: result }, reason: "gate says stop" }
"#;

/// The Run waits for its started nodes, and the last of them reaches `End`
/// without a reason: by its own edge, by a collection's barrier, or by the
/// `done` port of a legacy loop. The reason deferred meanwhile still ends it.
#[tokio::test]
async fn a_deferred_halt_is_not_lost_to_the_last_node_reaching_end() {
    let one_topic = "---\ntopics: [one]\n---\n";
    for (yaml, last_nodes) in [
        (GATE_BESIDE_A_NODE, vec![("slow", "done\n")]),
        (
            GATE_BESIDE_A_COLLECTION,
            vec![("list", one_topic), ("item", "done\n")],
        ),
        (
            GATE_BESIDE_A_LOOP_NODE,
            vec![("list", "done\n"), ("item", "done\n")],
        ),
    ] {
        let w = world();
        seed_frozen(&w, "r1", &waiting(yaml)).await;
        advance_run(&w.runs, "r1").await;

        complete(&w, "gate", "done\n").await;
        settle().await;
        for (node_id, output) in last_nodes {
            assert_eq!(
                state(&w, "r1").status,
                RunStatus::Running,
                "waits for {node_id}: {:?}",
                kinds(&w, "r1")
            );
            complete(&w, node_id, output).await;
            settle().await;
        }

        assert_halted_with_nothing_live(&w);
        assert!(!kinds(&w, "r1").contains(&EventKind::RunCompleted));
    }
}
