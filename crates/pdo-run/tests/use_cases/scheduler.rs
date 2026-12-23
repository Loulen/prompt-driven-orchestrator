//! The scheduler drives a Run as a transition: under an extension that
//! refuses everything, it still spawns, completes and ends the Run, and it
//! never asks the Autorisation d'opération (ADR-0081, D10).

use pdo_kernel::Actor;
use pdo_run::application::commands::RunCommandRequest;
use pdo_run::application::complete_node::CompleteNode;
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::RunStatus;
use pdo_workspace::adapters::fs::injected_ledger;

use crate::fakes::*;
use crate::graph_text::pipeline;

#[tokio::test]
async fn a_refused_extension_blocks_no_run_the_scheduler_drives() {
    let w = world();
    seed_relay(&w, "r1").await;
    *w.host.refuse.lock().unwrap() = true;
    advance_run(&w.runs, "r1").await;
    let started = [EventKind::RunStarted, EventKind::NodeStarted];
    assert_eq!(kinds(&w, "r1"), started);

    // The agent's completion is its gesture: allowed here, asked once.
    *w.host.refuse.lock().unwrap() = false;
    write_out(&w, "r1", "worker");
    let completion = CompleteNode {
        run_id: "r1".into(),
        node_id: "worker".into(),
        iter: 1,
        auto: false,
    };
    let answer = w
        .runs
        .complete_node(&Actor::LocalOperator, completion)
        .await;
    assert_eq!(answer.status(), 200);

    // From here on the extension refuses everything: the detached tail still
    // spawns `second`, because a spawn is a transition.
    *w.host.refuse.lock().unwrap() = true;
    eventually(&w, "r1", "second spawns", |kinds| {
        kinds
            .iter()
            .filter(|k| **k == EventKind::NodeStarted)
            .count()
            == 2
    })
    .await;
    let asked = w.host.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1, "only the completion was asked: {asked:?}");
}

/// A Run started before its pipeline was frozen in its first event still follows it.
#[tokio::test]
async fn a_run_whose_first_event_holds_no_pipeline_is_driven_from_its_file() {
    let w = world();
    let file = pipeline("start -> end").to_string();
    seed_run_of(&w, "r1", &file).await;
    advance_run(&w.runs, "r1").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);
}

/// CORE-503: a Runner given to the Run later gets what the operator wrote for a skipped node.
#[tokio::test]
async fn the_outputs_of_a_node_skipped_by_hand_are_kept_for_the_next_runner() {
    let w = world();
    let file = pipeline("start -> a\na -> b\nb -> end").to_string();
    seed_frozen(&w, "r1", &file).await;
    advance_run(&w.runs, "r1").await;
    let skip = r#"{"kind": "skip_node", "node_id": "b", "overrides": {"out": "by hand"}}"#;
    let skip: RunCommandRequest = serde_json::from_str(skip).unwrap();
    let skipped = w.runs.run_command(&Actor::LocalOperator, "r1".into(), skip);
    assert_eq!(Box::pin(skipped).await.status(), 200);
    let kept = injected_ledger::pending(&worktree(&w, "r1"));
    assert!(kept.contains_key("b/iter-1/out/output.md"), "{kept:?}");
}
