//! The verdict of an agent (`pdo complete`, `skip`, `fail`) on an iteration that
//! is already over, or that another verdict ends meanwhile: it changes nothing,
//! says so, and leaves the end of the Run to whoever ended the node (CORE-666).

use axum::body::to_bytes;
use axum::response::Response;
use pdo_kernel::Actor;
use pdo_run::application::complete_node::CompleteNode;
use pdo_run::application::fail_node::FailNode;
use pdo_run::application::skip_node::SkipNode;
use pdo_run::domain::event::{Event, EventKind};
use pdo_run::domain::state::RunStatus;

use crate::fakes::*;

fn agent() -> Actor {
    Actor::Agent {
        run_id: "r1".into(),
        node_id: "worker".into(),
    }
}

/// `r1`, its `worker` running. `auto_fail` is the Run's own.
async fn working(auto_fail: bool) -> World {
    let w = world();
    seed_relay_with(&w, "r1", serde_json::json!({ "auto_fail": auto_fail })).await;
    append(&w, EventKind::NodeStarted, Some("worker")).await;
    w
}

async fn append(w: &World, kind: EventKind, node: Option<&str>) {
    let event = event("r1", kind, node);
    w.runs.append_event().execute(&event).await.unwrap();
}

/// The events another writer appends between the check of the next verdict and
/// its own append.
fn overtaken_by(w: &World, events: Vec<Event>) {
    *w.store.overtaken_by.lock().unwrap() = events;
}

async fn fail(w: &World) -> Response {
    let command = FailNode {
        run_id: "r1".into(),
        node_id: "worker".into(),
        iter: Some(1),
        reason: "broken".into(),
    };
    w.runs.fail_node(&agent(), command).await
}

async fn skip(w: &World) -> Response {
    let command = SkipNode {
        run_id: "r1".into(),
        node_id: "worker".into(),
        iter: Some(1),
        reason: "nothing".into(),
    };
    w.runs.skip_node(&agent(), command).await
}

async fn complete(w: &World) -> Response {
    let command = CompleteNode {
        run_id: "r1".into(),
        node_id: "worker".into(),
        iter: 1,
        auto: false,
    };
    w.runs.complete_node(&agent(), command).await
}

/// `200`, `noop: true`, a reason.
async fn assert_noop(response: Response) {
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&bytes)));
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["noop"], true, "{body}");
    assert!(
        body["reason"].as_str().is_some_and(|r| !r.is_empty()),
        "{body}"
    );
}

#[tokio::test]
async fn a_failure_of_a_completed_node_leaves_its_finished_run_as_it_was() {
    for auto_fail in [true, false] {
        let w = working(auto_fail).await;
        append(&w, EventKind::NodeCompleted, Some("worker")).await;
        append(&w, EventKind::RunCompleted, None).await;
        let before = kinds(&w, "r1");

        assert_noop(fail(&w).await).await;

        settle().await;
        assert_eq!(kinds(&w, "r1"), before, "auto_fail={auto_fail}");
        assert_eq!(state(&w, "r1").status, RunStatus::Completed);
    }
}

#[tokio::test]
async fn a_failure_of_a_completed_node_does_not_stop_a_run_at_work() {
    for auto_fail in [true, false] {
        let w = working(auto_fail).await;
        append(&w, EventKind::NodeCompleted, Some("worker")).await;
        append(&w, EventKind::NodeStarted, Some("second")).await;
        let before = kinds(&w, "r1");

        assert_noop(fail(&w).await).await;

        settle().await;
        assert_eq!(kinds(&w, "r1"), before, "auto_fail={auto_fail}");
        assert_eq!(state(&w, "r1").status, RunStatus::Running);
    }
}

#[tokio::test]
async fn a_second_failure_is_not_recorded_twice() {
    let w = working(true).await;
    assert_eq!(fail(&w).await.status().as_u16(), 200);
    eventually(&w, "r1", "the run fails", |kinds| {
        kinds.contains(&EventKind::RunFailed)
    })
    .await;
    settle().await;
    let before = kinds(&w, "r1");

    assert_noop(fail(&w).await).await;

    settle().await;
    assert_eq!(kinds(&w, "r1"), before);
}

#[tokio::test]
async fn a_skip_overtaken_by_a_completion_does_not_end_the_run() {
    // The Run still live, then already ended by that completion.
    for ended in [false, true] {
        let w = working(false).await;
        let mut others = vec![event("r1", EventKind::NodeCompleted, Some("worker"))];
        if ended {
            others.push(event("r1", EventKind::RunCompleted, None));
        }
        overtaken_by(&w, others);

        assert_noop(skip(&w).await).await;

        settle().await;
        let kinds = kinds(&w, "r1");
        assert!(!kinds.contains(&EventKind::RunSkipped), "{kinds:?}");
        assert_eq!(
            kinds
                .iter()
                .filter(|k| **k == EventKind::NodeCompleted)
                .count(),
            1,
            "{kinds:?}"
        );
    }
}

/// The mirror: the tail of the overtaken completion would launch `second` in a
/// Run the skip is ending.
#[tokio::test]
async fn a_completion_overtaken_by_a_skip_launches_nothing() {
    let w = working(false).await;
    write_out(&w, "r1", "worker");
    let mut skipped = event("r1", EventKind::NodeCompleted, Some("worker"));
    skipped.payload = Some(serde_json::json!({ "skipped": true, "reason": "nothing" }));
    overtaken_by(&w, vec![skipped]);

    assert_noop(complete(&w).await).await;

    settle().await;
    let kinds = kinds(&w, "r1");
    assert_eq!(
        kinds
            .iter()
            .filter(|k| **k == EventKind::NodeStarted)
            .count(),
        1,
        "only worker ever started: {kinds:?}"
    );
}
