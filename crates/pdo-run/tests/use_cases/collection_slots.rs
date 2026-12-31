//! A collection at the session cap (CORE-675): each item takes its own slot, an
//! item without one waits for it, then starts, and holds back none at work.
//!
//! As in `waiting_resume.rs`, the Run `held` holds a slot from the log.

use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::application::scheduler::node_completion::retry_waiting_nodes;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::collection_end_reason::fan;
use crate::end_race::command;
use crate::fakes::*;
use crate::halt_at_end::{complete, complete_lap};
use crate::waiting_resume::{cap, free_the_slot, take_the_slot};

/// A Run of `list → item` whose `list` gave `items` topics, at a cap of
/// `session_cap`; `held` takes one of the slots when `shared`.
async fn fanned_out(items: usize, session_cap: i64, shared: bool) -> World {
    let w = world();
    cap(&w, 20);
    if shared {
        take_the_slot(&w).await;
    }
    seed_frozen(&w, "r1", &fan(&[""], "")).await;
    advance_run(&w.runs, "r1").await;
    cap(&w, session_cap);
    let topics = vec!["topic"; items].join(", ");
    complete(&w, "list", &format!("---\ntopics: [{topics}]\n---\n")).await;
    settle().await;
    w
}

/// The items of `r1` at `status`, by lap.
fn items(w: &World, status: NodeStatus) -> Vec<i64> {
    let run = state(w, "r1");
    let rows = run.nodes["item"].iterations.iter();
    rows.filter(|row| row.status == status)
        .map(|row| row.iter)
        .collect()
}

fn at_work(w: &World) -> Vec<i64> {
    items(w, NodeStatus::Running)
}

fn waiting(w: &World) -> Vec<i64> {
    items(w, NodeStatus::Waiting)
}

fn sessions(w: &World) -> usize {
    w.tmux.live.lock().unwrap().len()
}

fn waits_written(w: &World) -> usize {
    let log = kinds(w, "r1");
    log.iter().filter(|k| **k == EventKind::NodeWaiting).count()
}

async fn end_item(w: &World, item: i64) {
    complete_lap(w, "item", item, "done\n").await;
    settle().await;
}

#[tokio::test]
async fn an_item_that_waits_starts_once_its_sibling_ends_and_the_run_completes() {
    let w = fanned_out(2, 2, true).await;
    assert_eq!((at_work(&w), waiting(&w)), (vec![1], vec![2]));

    end_item(&w, 1).await;
    assert_eq!((at_work(&w), waiting(&w)), (vec![2], vec![]));

    end_item(&w, 2).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

#[tokio::test]
async fn a_collection_never_runs_more_items_than_the_cap_and_another_run_waits_beside_it() {
    let w = fanned_out(5, 2, false).await;
    assert_eq!((at_work(&w), waiting(&w)), (vec![1, 2], vec![3, 4, 5]));
    seed_relay(&w, "other").await;
    advance_run(&w.runs, "other").await;
    let worker = |w: &World| state(w, "other").nodes["worker"].status.clone();
    assert_eq!(worker(&w), NodeStatus::Waiting);

    for ended in 1..=5 {
        assert_eq!(sessions(&w), 2, "before item {ended} ends");
        end_item(&w, ended).await;
    }
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    assert_eq!(worker(&w), NodeStatus::Running);
    assert_eq!(sessions(&w), 1);
}

#[tokio::test]
async fn items_that_all_wait_start_one_after_the_other() {
    let w = fanned_out(3, 1, true).await;
    assert_eq!((at_work(&w), waiting(&w)), (vec![], vec![1, 2, 3]));
    let node = &state(&w, "r1").nodes["item"];
    assert_eq!((&node.status, node.iter), (&NodeStatus::Waiting, 1));

    free_the_slot(&w).await;
    retry_waiting_nodes(&w.runs).await;
    for item in 1..=3 {
        assert_eq!(at_work(&w), [item]);
        end_item(&w, item).await;
    }
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

/// Each ask counts every live Run under the admission lock: a sweep at a full
/// cap asks once for the collection, not once per item.
#[tokio::test]
async fn a_sweep_at_a_full_cap_asks_for_one_item_only() {
    let w = fanned_out(5, 1, true).await;
    let before = waits_written(&w);
    retry_waiting_nodes(&w.runs).await;
    assert_eq!(waits_written(&w), before + 1);
    assert_eq!(waiting(&w), [1, 2, 3, 4, 5]);
}

/// A person marks done an item that never started: it did no work to deliver,
/// and the ones at work and waiting go on.
#[tokio::test]
async fn an_item_marked_done_while_it_waits_leaves_the_others() {
    let w = fanned_out(3, 2, true).await;
    assert_eq!((at_work(&w), waiting(&w)), (vec![1], vec![2, 3]));
    let dir = worktree(&w, "r1").join(".pdo/artifacts/item/iter-2/out");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("output.md"), "by hand\n").unwrap();
    let done = serde_json::json!({ "kind": "mark_node_done", "node_id": "item", "iter": 2 });
    command(&w, done).await;
    settle().await;
    assert_eq!((at_work(&w), waiting(&w)), (vec![1], vec![3]));

    end_item(&w, 1).await;
    end_item(&w, 3).await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}
