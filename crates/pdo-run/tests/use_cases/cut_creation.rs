//! A creation the stop of the daemon cut before its first node (CORE-776): the
//! boot recovery leaves it alone, then the resumption finishes it. Each test
//! stops the creation right after one event of its log.

use std::sync::Arc;

use pdo_kernel::Actor;
use pdo_run::application::boot_recovery::run_boot_recovery;
use pdo_run::application::create_run::{CreateRunRequest, InputFile};
use pdo_run::application::scheduler::stall::{reconcile_run_level_stall, StallPass};
use pdo_run::domain::event::EventKind;
use pdo_run::domain::run_stall::SPAWN_STALL_GRACE_SECS;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::fakes::*;
use crate::waiting_resume::{cap, free_the_slot, take_the_slot};

fn world_with_repository() -> World {
    let w = world();
    relay_repository(&w);
    w
}

/// A Run of the relay pipeline created by `who`, with a value for an
/// extension, a variable, a secret and an attachment.
fn request(w: &World, who: Actor) -> CreateRunRequest {
    let mut request: CreateRunRequest = serde_json::from_value(serde_json::json!({
        "pipeline": "relay",
        "input": "go",
        "target_repo": w.repo.path().to_string_lossy(),
        "extensions": { "some-ext": { "key": "value" } },
        "env": [
            { "name": "PLAIN", "value": "seen" },
            { "name": "HIDDEN", "value": "s3cret", "secret": true },
        ],
    }))
    .unwrap();
    request.created_by = Some(who);
    request
}

fn attachment() -> InputFile {
    InputFile {
        filename: "notes.txt".into(),
        data: b"read me".to_vec(),
        is_image: false,
    }
}

/// Create a Run and stop everything right after its first event of `kind`.
async fn cut_after(w: &World, kind: EventKind, request: CreateRunRequest) -> String {
    let pause = Arc::new(Pause {
        kind,
        reached: Default::default(),
        go: Default::default(),
    });
    *w.store.pause.lock().unwrap() = Some(pause.clone());
    let runs = w.runs.clone();
    let creating =
        tokio::spawn(async move { runs.start_run(request, vec![attachment()], None).await });
    pause.reached.notified().await;
    creating.abort();
    let _ = creating.await;
    let events = w.store.events.lock().unwrap();
    events.last().unwrap().run_id.clone()
}

/// What the next daemon does at its start.
async fn next_daemon(w: &World) {
    run_boot_recovery(&w.runs).await;
    w.runs.resume_cut_creations().await;
}

fn starts(w: &World, run_id: &str) -> usize {
    let kinds = kinds(w, run_id);
    kinds
        .iter()
        .filter(|k| **k == EventKind::NodeStarted)
        .count()
}

async fn until_started(w: &World, run_id: &str) {
    eventually(w, run_id, "its first node", |kinds| {
        kinds.contains(&EventKind::NodeStarted)
    })
    .await;
}

#[tokio::test]
async fn a_run_cut_right_after_its_start_is_written_starts_whoever_created_it() {
    let people = [
        Actor::LocalOperator,
        Actor::Trigger {
            trigger_id: "t1".into(),
        },
        Actor::Identified {
            namespace: "some-ext".into(),
            id: "someone".into(),
        },
    ];
    for who in people {
        let w = world_with_repository();
        let run_id = cut_after(&w, EventKind::RunStarted, request(&w, who)).await;
        assert_eq!(state(&w, &run_id).status, RunStatus::Running);
        // Down longer than the grace of a ready node nobody drives.
        age(&w, SPAWN_STALL_GRACE_SECS + 1);

        run_boot_recovery(&w.runs).await;
        assert_eq!(kinds(&w, &run_id), [EventKind::RunStarted]);
        assert!(w.host.told.lock().unwrap().is_empty());

        w.runs.resume_cut_creations().await;
        until_started(&w, &run_id).await;
        settle().await;
        assert_eq!(starts(&w, &run_id), 1);
        assert_eq!(w.tmux.opened.lock().unwrap().len(), 1);
        let run = state(&w, &run_id);
        assert_eq!(run.nodes["worker"].status, NodeStatus::Running);
        let told = w.host.told.lock().unwrap().clone();
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0].0.id, run_id);
        assert_eq!(told[0].1["some-ext"]["key"], "value");
    }
}

/// Whatever the log says of the Run is on disk by then.
#[tokio::test]
async fn all_a_run_needs_is_written_before_its_start_is() {
    let w = world_with_repository();
    let run_id = cut_after(&w, EventKind::RunStarted, request(&w, Actor::LocalOperator)).await;

    let run_dir = w.repo.path().join(".pdo/runs").join(&run_id);
    let read = |path: &str| std::fs::read_to_string(run_dir.join(path)).unwrap();
    assert_eq!(read("pipeline.yaml"), RELAY);
    assert_eq!(read("pipeline.prompts/worker.md"), "Do the work.\n");
    let input = "worktree/.pdo/artifacts/_input";
    assert_eq!(read(&format!("{input}/output.md")), "go");
    assert_eq!(read(&format!("{input}/notes.txt")), "read me");
    let stored = w.projects.3.lock().unwrap()[&run_id].clone();
    assert_eq!(stored[1].value.as_deref(), Some("s3cret"));
}

#[tokio::test]
async fn a_creation_the_log_refuses_leaves_no_file_and_no_secret() {
    let w = world_with_repository();
    *w.store.failing_summary.lock().unwrap() = true;
    let request = request(&w, Actor::LocalOperator);
    let refused = w.runs.start_run(request, vec![attachment()], None).await;
    assert_eq!(refused.unwrap_err().0, 500);

    let runs = std::fs::read_dir(w.repo.path().join(".pdo/runs"));
    let left: Vec<_> = runs.into_iter().flatten().flatten().collect();
    assert!(left.is_empty(), "{left:?}");
    let stored = w.projects.3.lock().unwrap().clone();
    assert!(stored.values().all(Vec::is_empty), "{stored:?}");
}

/// The extensions of the previous daemon take a while to be back: the sweep
/// does not take the Run for a stalled one meanwhile.
#[tokio::test]
async fn a_run_waits_for_the_extensions_to_be_back_without_being_parked() {
    let w = world_with_repository();
    let run_id = cut_after(&w, EventKind::RunStarted, request(&w, Actor::LocalOperator)).await;
    age(&w, SPAWN_STALL_GRACE_SECS + 1);
    let back = Arc::new(tokio::sync::Notify::new());
    *w.host.starting.lock().unwrap() = Some(back.clone());

    next_daemon(&w).await;
    settle().await;
    reconcile_run_level_stall(&w.runs, &run_id, StallPass::Live).await;
    assert_eq!(kinds(&w, &run_id), [EventKind::RunStarted]);

    back.notify_one();
    until_started(&w, &run_id).await;
    assert_eq!(w.host.told.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_run_paused_during_its_resumption_does_not_start() {
    let w = world_with_repository();
    let run_id = cut_after(&w, EventKind::RunStarted, request(&w, Actor::LocalOperator)).await;
    let back = Arc::new(tokio::sync::Notify::new());
    *w.host.starting.lock().unwrap() = Some(back.clone());
    next_daemon(&w).await;

    let paused = event(&run_id, EventKind::RunPaused, None);
    w.runs.append_event().execute(&paused).await.unwrap();
    back.notify_one();
    settle().await;
    let log = kinds(&w, &run_id);
    assert_eq!(log, [EventKind::RunStarted, EventKind::RunPaused]);
}

/// Resumed twice, at once or one after the other: one agent.
#[tokio::test]
async fn a_creation_resumed_twice_starts_one_agent() {
    let w = world_with_repository();
    let run_id = cut_after(&w, EventKind::RunStarted, request(&w, Actor::LocalOperator)).await;
    tokio::join!(w.runs.resume_cut_creations(), w.runs.resume_cut_creations());
    until_started(&w, &run_id).await;
    settle().await;
    next_daemon(&w).await;
    settle().await;
    assert_eq!(starts(&w, &run_id), 1);
    assert_eq!(w.host.told.lock().unwrap().len(), 1);
}

/// A creation under way in this very daemon is not a cut one.
#[tokio::test]
async fn a_creation_under_way_is_left_to_itself() {
    let w = world_with_repository();
    let pause = Arc::new(Pause {
        kind: EventKind::RunStarted,
        reached: Default::default(),
        go: Default::default(),
    });
    *w.store.pause.lock().unwrap() = Some(pause.clone());
    let (runs, asked) = (w.runs.clone(), request(&w, Actor::LocalOperator));
    let creating = tokio::spawn(async move { runs.start_run(asked, Vec::new(), None).await });
    pause.reached.notified().await;

    w.runs.resume_cut_creations().await;
    settle().await;
    pause.go.notify_one();
    let run_id = creating.await.unwrap().unwrap();
    settle().await;
    assert_eq!(starts(&w, &run_id), 1);
    assert_eq!(w.host.told.lock().unwrap().len(), 1);
}

/// Its pipeline is gone, the Run's own copy and the library's: it fails, saying
/// so, instead of staying `running` with nothing to start.
#[tokio::test]
async fn a_run_whose_pipeline_is_gone_fails_with_why() {
    let w = world_with_repository();
    let run_id = cut_after(&w, EventKind::RunStarted, request(&w, Actor::LocalOperator)).await;
    let run_dir = w.repo.path().join(".pdo/runs").join(&run_id);
    std::fs::remove_file(run_dir.join("pipeline.yaml")).unwrap();
    std::fs::remove_file(w.repo.path().join(".pdo/pipelines/relay.yaml")).unwrap();

    next_daemon(&w).await;
    settle().await;
    let run = state(&w, &run_id);
    assert_eq!(run.status, RunStatus::Failed);
    let reason = run.failure_reason.unwrap();
    assert!(
        reason.contains("before its pipeline was copied"),
        "{reason}"
    );
}

/// Nothing is started again for a Run that stopped, waits, or left its
/// creation already.
#[tokio::test]
async fn a_run_that_is_not_a_cut_creation_is_left_alone() {
    for (kind, node) in [
        (EventKind::RunPaused, None),
        (EventKind::RunHalted, None),
        (EventKind::RunCompleted, None),
        (EventKind::RunFailed, None),
        (EventKind::RunArchived, None),
        (EventKind::RunInterrupted, None),
        (EventKind::RunWaitingForRunner, None),
        (EventKind::NodeStarted, Some("worker")),
    ] {
        let w = world();
        seed_relay(&w, "r1").await;
        let after = event("r1", kind.clone(), node);
        w.runs.append_event().execute(&after).await.unwrap();
        w.runs.resume_cut_creations().await;
        settle().await;
        assert_eq!(kinds(&w, "r1"), [EventKind::RunStarted, kind]);
        assert!(w.tmux.opened.lock().unwrap().is_empty());
        assert!(w.host.told.lock().unwrap().is_empty());
    }
}

/// Its first node waited for a session slot: it still does, then takes it,
/// even on a daemon that ran no boot recovery (a nested one).
#[tokio::test]
async fn a_first_node_that_waited_for_a_slot_asks_again() {
    let w = world();
    cap(&w, 1);
    take_the_slot(&w).await;
    seed_relay(&w, "r1").await;
    w.runs.resume_cut_creations().await;
    settle().await;
    assert_eq!(state(&w, "r1").nodes["worker"].status, NodeStatus::Waiting);

    free_the_slot(&w).await;
    w.runs.resume_cut_creations().await;
    until_started(&w, "r1").await;
    settle().await;
    assert_eq!(starts(&w, "r1"), 1);
}

/// Paused before the stop, then resumed by hand: the creation is finished, the
/// extensions told, before the node starts.
#[tokio::test]
async fn a_cut_run_resumed_by_hand_finishes_its_creation_first() {
    let w = world_with_repository();
    let run_id = cut_after(&w, EventKind::RunStarted, request(&w, Actor::LocalOperator)).await;
    let paused = event(&run_id, EventKind::RunPaused, None);
    w.runs.append_event().execute(&paused).await.unwrap();
    next_daemon(&w).await;
    settle().await;
    assert_eq!(state(&w, &run_id).status, RunStatus::Paused);

    let resume = serde_json::from_value(serde_json::json!({ "kind": "resume_run" })).unwrap();
    let answer = w
        .runs
        .run_command(&Actor::LocalOperator, run_id.clone(), resume)
        .await;
    assert_eq!(answer.status(), 200);
    let body = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
    let body: serde_json::Value = serde_json::from_slice(&body.unwrap()).unwrap();
    let why = "its creation goes on, then its first nodes start";
    assert_eq!(
        body,
        serde_json::json!({ "ok": true, "run_status": "running", "reason": why })
    );
    until_started(&w, &run_id).await;
    settle().await;
    assert_eq!(starts(&w, &run_id), 1);
    assert_eq!(w.host.told.lock().unwrap().len(), 1);
}

/// Cut right after the `NodeStarted` of its first node, before its session.
async fn cut_before_the_session(w: &World) -> String {
    let run_id = cut_after(w, EventKind::NodeStarted, request(w, Actor::LocalOperator)).await;
    assert!(w.tmux.opened.lock().unwrap().is_empty());
    assert!(mark(w, &run_id).exists());
    run_id
}

/// What says that the session of the first node never opened.
fn mark(w: &World, run_id: &str) -> std::path::PathBuf {
    let session = pdo_session::domain::names::node_session_name(run_id, "worker", 1);
    let run_dir = w.repo.path().join(".pdo/runs").join(run_id);
    pdo_run::application::node::unopened::mark_path(&run_dir, &session)
}

fn interruptions(w: &World, run_id: &str) -> usize {
    let kinds = kinds(w, run_id);
    let interrupted = |k: &&EventKind| **k == EventKind::NodeInterrupted;
    kinds.iter().filter(interrupted).count()
}

/// Reserved, its session never opened: the boot recovery writes nothing, and
/// the resumption launches it, once, whatever the stops.
#[tokio::test]
async fn a_run_cut_before_the_session_of_its_first_node_opened_starts_one_agent() {
    let w = world_with_repository();
    let run_id = cut_before_the_session(&w).await;
    let log = kinds(&w, &run_id);
    run_boot_recovery(&w.runs).await;
    assert_eq!(kinds(&w, &run_id), log);

    // A second stop, at the same point.
    let pause = Arc::new(Pause {
        kind: EventKind::NodeStarted,
        reached: Default::default(),
        go: Default::default(),
    });
    *w.store.pause.lock().unwrap() = Some(pause.clone());
    w.runs.resume_cut_creations().await;
    pause.reached.notified().await;
    assert!(w.tmux.opened.lock().unwrap().is_empty());
    pause.go.notify_one();
    settle().await;

    assert_eq!(w.tmux.opened.lock().unwrap().len(), 1);
    assert!(!mark(&w, &run_id).exists());
    let run = state(&w, &run_id);
    assert_eq!(run.nodes["worker"].status, NodeStatus::Running);
    assert_eq!(run.nodes["worker"].iter, 1);
    assert_eq!(run.sessions_spawned, 1);
    assert_eq!(interruptions(&w, &run_id), 0);
    // Told before its `NodeStarted`, the log says it.
    assert_eq!(w.host.told.lock().unwrap().len(), 1);

    next_daemon(&w).await;
    settle().await;
    assert_eq!(w.tmux.opened.lock().unwrap().len(), 1);
}

/// A session that opened then died is no cut creation, nor one alive.
#[tokio::test]
async fn a_first_node_whose_session_opened_is_never_launched_again() {
    // Opened, then dead with the machine.
    let w = world_with_repository();
    let run_id = cut_before_the_session(&w).await;
    std::fs::remove_file(mark(&w, &run_id)).unwrap();
    next_daemon(&w).await;
    settle().await;
    assert_eq!(interruptions(&w, &run_id), 1);
    assert_eq!(starts(&w, &run_id), 1);
    assert!(w.tmux.opened.lock().unwrap().is_empty());

    // Alive: tmux made it after the stop.
    let w = world_with_repository();
    let run_id = cut_before_the_session(&w).await;
    let session = pdo_session::domain::names::node_session_name(&run_id, "worker", 1);
    w.tmux.live.lock().unwrap().insert(session);
    next_daemon(&w).await;
    settle().await;
    let run = state(&w, &run_id);
    assert_eq!(run.nodes["worker"].status, NodeStatus::Running);
    assert_eq!(starts(&w, &run_id), 1);
    assert!(w.tmux.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_run_paused_before_its_first_session_opened_starts_once_resumed() {
    let w = world_with_repository();
    let run_id = cut_before_the_session(&w).await;
    let paused = event(&run_id, EventKind::RunPaused, None);
    w.runs.append_event().execute(&paused).await.unwrap();
    next_daemon(&w).await;
    settle().await;
    assert_eq!(state(&w, &run_id).status, RunStatus::Paused);
    assert!(w.tmux.opened.lock().unwrap().is_empty());

    let resume = serde_json::from_value(serde_json::json!({ "kind": "resume_run" })).unwrap();
    let answer = w
        .runs
        .run_command(&Actor::LocalOperator, run_id.clone(), resume)
        .await;
    assert_eq!(answer.status(), 200);
    settle().await;
    assert_eq!(w.tmux.opened.lock().unwrap().len(), 1);
    assert_eq!(state(&w, &run_id).sessions_spawned, 1);
}
