//! The history of the Runs the extensions read: the Runs of a period
//! under their absorbed Pipeline, a Run's events in the shape of `/ws`, and
//! the Messages de pilotage of its agent attempts, for the Runs its reader may
//! read only.

use std::path::PathBuf;

use pdo_extension_api::RunPeriod;
use pdo_kernel::Actor;
use pdo_run::application::ports::RunStart;
use pdo_run::domain::event::{Event, EventKind};
use serde_json::{json, Value};

use crate::fakes::{row, Build, Host, Store, World};

const LOCAL: Actor = Actor::LocalOperator;

fn period() -> RunPeriod {
    RunPeriod::new("2026-11-01T00:00:00Z", "2026-12-01T00:00:00Z")
}

fn event(run: &str, kind: EventKind, node: Option<&str>, payload: Value) -> Event {
    Event {
        id: None,
        run_id: run.into(),
        ts: "2026-11-30T10:00:00Z".into(),
        kind,
        node_id: node.map(str::to_string),
        iter: node.map(|_| 1),
        payload: Some(payload),
    }
}

fn start(run: &str, payload: Value) -> RunStart {
    RunStart {
        run_id: run.into(),
        ts: "2026-11-30T10:00:00Z".into(),
        bucket: None,
        payload,
    }
}

/// `r1`, a completed Run of `deploy-old` (absorbed into `deploy`), version 4,
/// in P1, steered once in `write`; `r2`, its failed child Run in P2, of no
/// version, archived since.
fn two_runs(host: std::sync::Arc<Host>) -> World {
    let r1 = json!({
        "pipeline_id": "deploy-old", "pipeline_name": "Deploy (old)", "project_id": "p1",
        "pipeline_version": { "number": 4, "title": "v4" },
        "node_defs": [
            { "id": "build", "node_type": "script" },
            { "id": "write", "node_type": "agent", "isolated_worktree": true },
        ],
    });
    let r2 = json!({
        "pipeline_id": "review", "pipeline_name": "Review", "project_id": "p2",
        "parent_run_id": "r1", "parent_node_id": "write",
    });
    let mut build = Build {
        host,
        store: Store::holding(vec![row("pipeline", "", "deploy-old", "deploy")]),
        ..Build::default()
    };
    build.events.run_starts = vec![start("r1", r1.clone()), start("r2", r2.clone())];
    build.events.events.insert(
        "r1".into(),
        vec![
            event("r1", EventKind::RunStarted, None, r1),
            event("r1", EventKind::NodeStarted, Some("build"), json!({})),
            event(
                "r1",
                EventKind::NodeStarted,
                Some("write"),
                json!({ "harness": "claude", "session_id": "s-write" }),
            ),
            event(
                "r1",
                EventKind::NodeCompleted,
                Some("write"),
                json!({ "source": "mark_node_done" }),
            )
            .with_actor(&LOCAL),
            event(
                "r1",
                EventKind::NodeStarted,
                Some("chat"),
                json!({ "node_type": "agent", "harness": "opencode", "interactive": true }),
            ),
            event(
                "r1",
                EventKind::NodeStarted,
                Some("lost"),
                json!({ "node_type": "agent", "harness": "claude" }),
            ),
            event("r1", EventKind::RunCompleted, None, json!({})),
        ],
    );
    build.events.events.insert(
        "r2".into(),
        vec![
            event("r2", EventKind::RunStarted, None, r2),
            event("r2", EventKind::RunFailed, None, json!({})),
            event("r2", EventKind::RunArchived, None, json!({})),
        ],
    );
    let launch = json!({ "type": "user", "message": { "role": "user", "content": "the prompt" } });
    let typed = json!({ "type": "user", "message": { "role": "user", "content": "use v2" } });
    build
        .transcripts
        .sessions
        .insert("s-write".into(), format!("{launch}\n{typed}\n"));
    build.world()
}

#[tokio::test]
async fn the_runs_of_a_period_count_under_their_absorbed_pipeline_with_version_state_and_parent() {
    let world = two_runs(Host::allowing());
    let runs = world
        .stats
        .read_history()
        .runs(&LOCAL, &period())
        .await
        .unwrap();
    let summary: Vec<_> = runs
        .iter()
        .map(|run| {
            (
                run.run_id.as_str(),
                run.pipeline_id.as_str(),
                run.launched_pipeline_id.as_str(),
                run.pipeline_version,
                run.status.as_str(),
                run.archived,
                run.parent_run_id.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (
                "r1",
                "deploy",
                "deploy-old",
                Some(4),
                "completed",
                false,
                None
            ),
            ("r2", "review", "review", None, "failed", true, Some("r1")),
        ]
    );
    assert_eq!(runs[0].project_id.as_deref(), Some("p1"));
}

#[tokio::test]
async fn a_reader_lists_and_reads_only_the_runs_it_may_read() {
    let world = two_runs(Host::reading_only_in("p2"));
    let history = world.stats.read_history();
    let runs = history.runs(&LOCAL, &period()).await.unwrap();
    let ids: Vec<&str> = runs.iter().map(|r| r.run_id.as_str()).collect();
    assert_eq!(ids, ["r2"]);
    assert_eq!(history.events(&LOCAL, "r1").await.unwrap_err().status, 404);
    assert_eq!(
        history.steering(&LOCAL, "r1").await.unwrap_err().status,
        404
    );
    assert_eq!(history.events(&LOCAL, "r2").await.unwrap().len(), 3);
}

#[tokio::test]
async fn a_run_reads_its_events_in_the_shape_of_ws_with_the_actor_of_its_gestures() {
    let world = two_runs(Host::allowing());
    let history = world.stats.read_history();
    let events = history.events(&LOCAL, "r1").await.unwrap();
    let kinds: Vec<&str> = events.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(
        kinds,
        [
            "run_started",
            "node_started",
            "node_started",
            "node_completed",
            "node_started",
            "node_started",
            "run_completed"
        ]
    );
    let forced = &events[3];
    assert_eq!(forced.node_id.as_deref(), Some("write"));
    assert_eq!(forced.payload.as_ref().unwrap()["source"], "mark_node_done");
    assert_eq!(forced.actor(), Some(LOCAL));
    assert_eq!(events[0].actor(), None);
    assert_eq!(
        history.events(&LOCAL, "nowhere").await.unwrap_err().status,
        404
    );
}

#[tokio::test]
async fn the_steering_is_read_per_agent_attempt_and_says_unreadable_rather_than_zero() {
    let world = two_runs(Host::allowing());
    let steering = world
        .stats
        .read_history()
        .steering(&LOCAL, "r1")
        .await
        .unwrap();
    let read: Vec<_> = steering
        .iter()
        .map(|s| {
            (
                s.node_id.as_str(),
                s.harness.as_str(),
                s.interactive,
                s.messages,
                s.unreadable.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        read,
        [
            ("write", "claude", false, Some(1), None),
            (
                "chat",
                "opencode",
                true,
                None,
                Some("session not resolvable on opencode")
            ),
            ("lost", "claude", false, None, Some("no session identity")),
        ],
        "the script Node has no session"
    );
    // An isolated Node's session is looked for in its own sub-worktree, in
    // the run dir the Run froze.
    assert_eq!(
        world.transcripts.looked_in.lock().unwrap().first(),
        Some(&PathBuf::from("/nowhere/r1/nodes/write/iter-1"))
    );
    let quiet = world
        .stats
        .read_history()
        .steering(&LOCAL, "r2")
        .await
        .unwrap();
    assert!(quiet.is_empty(), "a Run without agent attempt");
}

#[tokio::test]
async fn a_malformed_or_inverted_period_is_refused_with_400_never_read_as_empty() {
    let world = two_runs(Host::allowing());
    let history = world.stats.read_history();
    for (from, to, named) in [
        ("garbage", "2026-12-01T00:00:00Z", "garbage"),
        ("2026-11-01T00:00:00Z", "x", "\"x\""),
        ("2026-12-01T00:00:00Z", "2026-11-01T00:00:00Z", "after"),
    ] {
        let unread = history
            .runs(&LOCAL, &RunPeriod::new(from, to))
            .await
            .unwrap_err();
        assert_eq!(unread.status, 400, "{from}..{to}");
        assert!(unread.message.contains(named), "{}", unread.message);
    }
    // An empty period (`from` = `to`) is a period, not a refusal.
    let empty = RunPeriod::new("2026-11-01T00:00:00Z", "2026-11-01T00:00:00Z");
    assert!(history.runs(&LOCAL, &empty).await.is_ok());
}
