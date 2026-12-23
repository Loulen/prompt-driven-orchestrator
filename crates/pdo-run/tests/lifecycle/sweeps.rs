//! What the start of the daemon and the liveness sweep leave alone.

use pretty_assertions::assert_eq;

use pdo_run::application::admission_count::count_global_live_sessions;
use pdo_run::application::boot_recovery;

use crate::harness::*;
use crate::helpers::*;

/// A Run archived while its node was live: the start does not visit it, and
/// nothing that runs meanwhile counts on its node (the session cap, the
/// liveness sweep). The background pass then marks the node `Interrupted`,
/// once.
#[tokio::test]
async fn a_node_left_live_in_an_archived_run_holds_nothing_and_ends_interrupted() {
    let state = test_state().await;
    let run_id = "archived-live";
    for (kind, node, iter) in [
        (event_log::EventKind::RunStarted, None, None),
        (event_log::EventKind::NodeStarted, Some("worker"), Some(1)),
        (event_log::EventKind::RunArchived, None, None),
    ] {
        let payload = node
            .is_none()
            .then(|| serde_json::json!({ "pipeline_name": "test" }));
        append_event(&state, &seed_event(run_id, kind, node, iter, payload))
            .await
            .unwrap();
    }
    let interruptions = || async {
        let events = load_events(&state.db, run_id).await.unwrap();
        count_events(&events, event_log::EventKind::NodeInterrupted, "worker")
    };
    let worker = || async {
        let events = load_events(&state.db, run_id).await.unwrap();
        let run = event_log::project(&events).unwrap();
        (run.status, run.nodes["worker"].status.clone())
    };

    boot_recovery::run_boot_recovery(&state.run).await;
    assert_eq!(
        count_global_live_sessions(&state.run).await,
        0,
        "no slot held"
    );
    pdo_run::application::stale::sweep::run_stale_detection(&state.run).await;
    assert_eq!(
        worker().await,
        (
            event_log::RunStatus::Archived,
            event_log::NodeStatus::Running
        ),
        "neither the start nor the sweep touches it"
    );

    boot_recovery::reconcile_archived_runs(&state.run).await;
    boot_recovery::reconcile_archived_runs(&state.run).await;
    assert_eq!(
        worker().await,
        (
            event_log::RunStatus::Archived,
            event_log::NodeStatus::Interrupted
        )
    );
    assert_eq!(interruptions().await, 1, "the second pass adds nothing");
}
