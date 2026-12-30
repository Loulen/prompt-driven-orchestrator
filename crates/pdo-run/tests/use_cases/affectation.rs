//! Where a Run runs (CORE-388): a Runner declared lost interrupts the live
//! nodes of the Runs on it and of no other; the Affectation is read back
//! from the journal; a Run without one is on the embedded Runner; a Run en
//! préparation (CORE-441) is left to its preparation by a lost Runner, and a
//! restart without a provider fails it with why.

use pdo_extension_api::RunnerId;
use pdo_run::application::affectation::{runner_lost_since_assignment, RUNNER_LOST};
use pdo_run::application::preparation::NO_PROVIDER_ANY_MORE;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::fakes::*;

/// A Run of the relay pipeline whose `worker` is live.
async fn live_worker(w: &World, run_id: &str) {
    seed_relay(w, run_id).await;
    w.runs
        .append_event()
        .execute(&event(run_id, EventKind::NodeStarted, Some("worker")))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_lost_runner_interrupts_the_live_nodes_of_its_runs_and_of_no_other() {
    // (and records the loss in the journal of each of its Runs)
    let w = world();
    live_worker(&w, "on-r1").await;
    live_worker(&w, "embedded").await;
    let r1 = RunnerId::new("r1");
    w.runs.runners().record("on-r1", Some(r1.clone()));

    w.runs.runner_lost(&r1, "its machine is gone").await;

    let lost = state(&w, "on-r1");
    let worker = &lost.nodes["worker"];
    assert_eq!(worker.status, NodeStatus::Interrupted);
    let reason = worker.failure_reason.clone().unwrap_or_default();
    assert!(
        reason.starts_with("runner_lost: the Runner r1 was declared lost"),
        "{reason}"
    );
    assert!(reason.contains("its machine is gone"), "{reason}");
    assert_eq!(lost.awaiting_reason_code.as_deref(), Some(RUNNER_LOST));
    assert_eq!(
        state(&w, "embedded").nodes["worker"].status,
        NodeStatus::Running,
        "a Run on another Runner is untouched"
    );
    let events: Vec<_> = w.store.events.lock().unwrap().clone();
    let log: Vec<_> = events.into_iter().filter(|e| e.run_id == "on-r1").collect();
    assert_eq!(
        runner_lost_since_assignment(&log).as_deref(),
        Some("r1"),
        "the loss is in the journal: the next launch moves the Run"
    );
    assert!(!kinds(&w, "embedded").contains(&EventKind::RunAssigned));
}

#[tokio::test]
async fn a_run_assigned_to_a_provided_runner_reads_so_and_a_journal_without_reads_embedded() {
    let w = world();
    seed_relay(&w, "assigned").await;
    let mut assigned = event("assigned", EventKind::RunAssigned, None);
    assigned.payload = Some(serde_json::json!({
        "runner": "r1",
        "workspace_root": "/runner/assigned",
    }));
    w.runs.append_event().execute(&assigned).await.unwrap();
    let state_of = state(&w, "assigned");
    assert_eq!(state_of.affectation.runner.as_deref(), Some("r1"));
    assert_eq!(
        state_of.affectation.runner_workspace.as_deref(),
        Some("/runner/assigned")
    );

    seed_relay(&w, "old").await;
    assert_eq!(state(&w, "old").affectation.runner, None);

    // A relaunch elsewhere: the last Affectation wins.
    let mut moved = event("assigned", EventKind::RunAssigned, None);
    moved.payload = Some(serde_json::json!({ "runner": null, "relaunch_of": "r1" }));
    w.runs.append_event().execute(&moved).await.unwrap();
    assert_eq!(state(&w, "assigned").affectation.runner, None);
}

/// CORE-732: a relaunch moves the Run before it reopens it, or is refused once
/// moved. The Run names the Runner it is on now, and stays ended.
#[tokio::test]
async fn a_run_moved_while_it_is_ended_names_its_new_runner_and_stays_ended() {
    let w = world();
    live_worker(&w, "ended").await;
    let on = |runner: &str, name: &str, root: &str| {
        let mut assigned = event("ended", EventKind::RunAssigned, None);
        assigned.payload = Some(serde_json::json!({
            "runner": runner, "runner_name": name, "workspace_root": root,
        }));
        assigned
    };
    let halted = event("ended", EventKind::RunHalted, None);
    for event in [on("r1", "Box 1", "/r1"), halted, on("r2", "Box 2", "/r2")] {
        w.runs.append_event().execute(&event).await.unwrap();
    }

    let run = state(&w, "ended");
    assert_eq!(run.status, RunStatus::Halted);
    assert!(run.completed_at.is_some());
    let now = &run.affectation;
    assert_eq!(now.runner.as_deref(), Some("r2"));
    assert_eq!(now.runner_name.as_deref(), Some("Box 2"));
    assert_eq!(now.runner_workspace.as_deref(), Some("/r2"));
}

/// CORE-732: the launch of `worker` failed on the closed link, then its
/// Runner was declared lost: no lap is at work any more, yet the node was lost.
#[tokio::test]
async fn a_runner_lost_while_it_launched_a_node_lost_that_node() {
    let w = world();
    live_worker(&w, "launching").await;
    let r1 = RunnerId::new("r1");
    w.runs.runners().record("launching", Some(r1.clone()));
    let mut unanswered = event("launching", EventKind::NodeInterrupted, Some("worker"));
    unanswered.payload = Some(serde_json::json!({
        "reason_code": "runner_unreachable",
        "reason": "runner_unreachable: the link to the Runner closed",
    }));
    w.runs.append_event().execute(&unanswered).await.unwrap();
    let before = state(&w, "launching");
    assert_eq!(
        before.awaiting_reason_code.as_deref(),
        Some("runner_unreachable")
    );

    w.runs.runner_lost(&r1, "its process exited").await;

    let run = state(&w, "launching");
    let reason = run.nodes["worker"].failure_reason.clone().unwrap();
    let told = "runner_lost: the Runner r1 was declared lost by its provider (its process exited)";
    assert!(reason.starts_with(told), "{reason}");
    assert_eq!(run.awaiting_reason_code.as_deref(), Some(RUNNER_LOST));
    assert_eq!(run.awaiting_reason, Some(reason));
}

#[tokio::test]
async fn a_run_lost_between_two_nodes_is_marked_lost_too() {
    let w = world();
    seed_relay(&w, "idle").await;
    let r1 = RunnerId::new("r1");
    w.runs.runners().record("idle", Some(r1.clone()));
    w.runs.runner_lost(&r1, "gone").await;
    let events: Vec<_> = w.store.events.lock().unwrap().clone();
    let log: Vec<_> = events.into_iter().filter(|e| e.run_id == "idle").collect();
    assert_eq!(runner_lost_since_assignment(&log).as_deref(), Some("r1"));
    assert_eq!(state(&w, "idle").affectation.runner.as_deref(), Some("r1"));
}

#[tokio::test]
async fn without_a_provider_no_affectation_is_asked_nor_loaded_and_a_relaunch_moves_nothing() {
    let w = world();
    live_worker(&w, "plain").await;
    assert!(!w.runs.runners().has_provider());
    w.runs.load_assignments().await.unwrap();
    assert_eq!(w.runs.runners().runner_of("plain"), None);
    assert_eq!(w.runs.relaunch_elsewhere("plain").await, Ok(None));
    assert!(!kinds(&w, "plain").contains(&EventKind::RunAssigned));
}

/// A Run en préparation (CORE-441) on the Runner `r1`, nothing started.
async fn preparing(w: &World, run_id: &str) {
    seed_relay(w, run_id).await;
    let mut prepared = event(run_id, EventKind::RunPreparing, None);
    prepared.payload = Some(serde_json::json!({
        "runner": "r1",
        "runner_name": "Box 1",
        "phase": "cloning",
    }));
    w.runs.append_event().execute(&prepared).await.unwrap();
    assert_eq!(state(w, run_id).status, RunStatus::Preparing);
}

#[tokio::test]
async fn a_lost_runner_leaves_a_run_in_preparation_to_its_preparation() {
    // Nothing of it is there yet: its preparation fails by itself, saying the
    // link went down; the loss does not make it `running`.
    let w = world();
    preparing(&w, "prep").await;
    let r1 = RunnerId::new("r1");
    w.runs.runners().record("prep", Some(r1.clone()));
    w.runs.runner_lost(&r1, "gone").await;
    assert_eq!(state(&w, "prep").status, RunStatus::Preparing);
    assert!(!kinds(&w, "prep").contains(&EventKind::RunAssigned));
}

#[tokio::test]
async fn a_restart_without_a_provider_fails_a_run_in_preparation_with_why() {
    let w = world();
    preparing(&w, "prep").await;
    seed_relay(&w, "other").await;
    assert!(!w.runs.runners().has_provider());

    w.runs.resume_preparing_runs().await;

    let failed = state(&w, "prep");
    assert_eq!(failed.status, RunStatus::Failed, "none is left preparing");
    assert_eq!(failed.failure_reason.as_deref(), Some(NO_PROVIDER_ANY_MORE));
    assert_eq!(failed.affectation.preparation, None);
    assert_eq!(state(&w, "other").status, RunStatus::Running, "untouched");
}

#[tokio::test]
async fn a_lost_runner_asks_again_for_the_waiting_runs() {
    // A Run refused a Runner that drained waits for another one: the loss of
    // that Runner asks again, without waiting for a place to free.
    let w = world();
    seed_relay(&w, "queued").await;
    w.runs
        .append_event()
        .execute(&event("queued", EventKind::RunWaitingForRunner, None))
        .await
        .unwrap();

    w.runs.runner_lost(&RunnerId::new("r1"), "gone").await;

    // Without a provider, a waiting Run asked again leaves for the embedded
    // Runner.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !kinds(&w, "queued").contains(&EventKind::RunAssigned) {
        assert!(
            std::time::Instant::now() < deadline,
            "the waiting Run was not asked again"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}
