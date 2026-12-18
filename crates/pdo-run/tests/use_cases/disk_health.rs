//! The Santé du disque (CORE-396): the footprints are measured in the
//! background, never by a read; a read probes the filesystems of the roots of
//! Runs and tells an administrator everything, anyone else the level alone.

use pdo_kernel::Actor;
use pdo_run::domain::build_cache::{CACHEDIR_TAG, CACHEDIR_TAG_SIGNATURE};
use pdo_run::domain::disk_health::{DiskLevel, DiskThresholds};
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::RunStatus;

use crate::fakes::*;

/// A Run started in `repo` (in `project` when given), then `then` run events.
async fn seed(
    w: &World,
    run_id: &str,
    repo: &std::path::Path,
    project: Option<&str>,
    then: &[EventKind],
) {
    let mut started = event(run_id, EventKind::RunStarted, None);
    started.payload = Some(serde_json::json!({
        "pipeline_name": "relay",
        "input": "go",
        "target_repo": repo.to_string_lossy(),
        "project_id": project,
    }));
    w.runs.append_event().execute(&started).await.unwrap();
    for kind in then {
        w.runs
            .append_event()
            .execute(&event(run_id, kind.clone(), None))
            .await
            .unwrap();
    }
}

fn write(path: &std::path::Path, bytes: usize) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, vec![b'x'; bytes]).unwrap();
}

/// A Run's directory under `repo`, with `files` bytes of source and a
/// `target/` cache of `cache` bytes (its tag included).
fn run_dir(repo: &std::path::Path, run_id: &str, files: usize, cache: usize) {
    let worktree = repo.join(".pdo/runs").join(run_id).join("worktree");
    write(&worktree.join("src/lib.rs"), files);
    if cache > 0 {
        let target = worktree.join("target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join(CACHEDIR_TAG), CACHEDIR_TAG_SIGNATURE).unwrap();
        write(
            &target.join("debug/blob"),
            cache - CACHEDIR_TAG_SIGNATURE.len(),
        );
    }
}

const CRITICAL_EVERYWHERE: DiskThresholds = DiskThresholds {
    warn_pct: 1,
    critical_pct: 2,
};

/// Thresholds no real disk reaches.
const NEVER: DiskThresholds = DiskThresholds {
    warn_pct: 99,
    critical_pct: 100,
};

#[tokio::test]
async fn before_a_measurement_the_runs_are_empty_and_measured_at_null() {
    let w = world();
    seed(&w, "r1", w.repo.path(), None, &[]).await;
    run_dir(w.repo.path(), "r1", 10, 0);

    let health = w
        .runs
        .read_disk_health(&Actor::LocalOperator, DiskThresholds::default())
        .await;
    assert_eq!(health.measured_at, None);
    assert_eq!(health.runs.unwrap().len(), 0, "a read never walks");
    assert_eq!(health.filesystems.unwrap().len(), 1);
}

#[tokio::test]
async fn a_measurement_lists_live_and_terminal_runs_heaviest_first_never_archived_ones_torn_down() {
    let w = world();
    let other = tempfile::tempdir().unwrap();
    seed(&w, "live", w.repo.path(), None, &[]).await;
    seed(&w, "done", other.path(), None, &[EventKind::RunCompleted]).await;
    seed(
        &w,
        "gone",
        w.repo.path(),
        None,
        &[EventKind::RunCompleted, EventKind::RunArchived],
    )
    .await;
    seed(
        &w,
        "tearing",
        w.repo.path(),
        None,
        &[EventKind::RunCompleted, EventKind::RunArchived],
    )
    .await;
    run_dir(w.repo.path(), "live", 1_000, 0);
    run_dir(other.path(), "done", 100, 50_000);
    // Archived, its teardown done: no folder. Archived, its teardown going
    // on: its folder still holds room.
    run_dir(w.repo.path(), "tearing", 500, 0);

    assert!(w.runs.measure_disk_footprints().await);
    let health = w
        .runs
        .read_disk_health(&Actor::LocalOperator, DiskThresholds::default())
        .await;
    assert!(health.measured_at.is_some());
    let runs = health.runs.unwrap();
    let ids: Vec<&str> = runs.iter().map(|r| r.run_id.as_str()).collect();
    assert_eq!(
        ids,
        ["done", "live", "tearing"],
        "heaviest first, the archived one torn down absent"
    );
    assert_eq!(runs[2].status, RunStatus::Archived);

    let done = &runs[0];
    assert_eq!(done.status, RunStatus::Completed);
    assert_eq!(done.pipeline_name, "relay");
    assert_eq!(done.effective_repo, other.path().to_string_lossy());
    assert_eq!(done.build_cache_bytes, 50_000);
    assert_eq!(done.footprint_bytes, 50_100);
    let live = &runs[1];
    assert_eq!(live.status, RunStatus::Running);
    assert_eq!((live.footprint_bytes, live.build_cache_bytes), (1_000, 0));
}

#[tokio::test]
async fn a_run_archived_and_torn_down_after_the_measurement_leaves_the_list() {
    let w = world();
    seed(&w, "r1", w.repo.path(), None, &[EventKind::RunCompleted]).await;
    run_dir(w.repo.path(), "r1", 10, 0);
    w.runs.measure_disk_footprints().await;
    w.runs
        .append_event()
        .execute(&event("r1", EventKind::RunArchived, None))
        .await
        .unwrap();
    std::fs::remove_dir_all(w.repo.path().join(".pdo/runs/r1")).unwrap();

    let health = w
        .runs
        .read_disk_health(&Actor::LocalOperator, DiskThresholds::default())
        .await;
    assert!(health.runs.unwrap().is_empty());
}

#[tokio::test]
async fn the_level_follows_the_thresholds_on_each_filesystem_and_globally() {
    let w = world();
    let health = w
        .runs
        .read_disk_health(&Actor::LocalOperator, CRITICAL_EVERYWHERE)
        .await;
    assert_eq!(health.level, DiskLevel::Critical);
    assert_eq!(health.thresholds, CRITICAL_EVERYWHERE);
    let filesystems = health.filesystems.unwrap();
    assert!(filesystems.iter().all(|fs| fs.level == DiskLevel::Critical));
    assert!(filesystems
        .iter()
        .all(|fs| fs.total_bytes >= fs.available_bytes));

    let health = w.runs.read_disk_health(&Actor::LocalOperator, NEVER).await;
    assert_ne!(health.level, DiskLevel::Critical);
}

#[tokio::test]
async fn two_roots_on_one_filesystem_make_one_entry() {
    let w = world();
    let other = tempfile::tempdir().unwrap();
    seed(&w, "r1", w.repo.path(), None, &[]).await;
    seed(&w, "r2", other.path(), None, &[]).await;
    std::fs::create_dir_all(w.repo.path().join(".pdo/runs")).unwrap();
    let health = w
        .runs
        .read_disk_health(&Actor::LocalOperator, DiskThresholds::default())
        .await;
    let same_fs = {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(w.repo.path()).unwrap().dev()
            == std::fs::metadata(other.path()).unwrap().dev()
    };
    if same_fs {
        assert_eq!(health.filesystems.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn a_non_administrator_gets_the_level_alone() {
    let w = world();
    seed(&w, "r1", w.repo.path(), None, &[]).await;
    run_dir(w.repo.path(), "r1", 10, 0);
    w.runs.measure_disk_footprints().await;
    *w.host.refuse_admin.lock().unwrap() = true;

    let health = w
        .runs
        .read_disk_health(&Actor::LocalOperator, CRITICAL_EVERYWHERE)
        .await;
    assert_eq!(health.level, DiskLevel::Critical);
    assert!(health.measured_at.is_some());
    assert!(health.filesystems.is_none());
    assert!(health.runs.is_none());
    assert!(health.runners.is_none(), "no Runner's figures either");
    let json = serde_json::to_value(&health).unwrap();
    let mut keys: Vec<&String> = json.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["level", "measured_at", "thresholds"]);
}

#[tokio::test]
async fn an_administrator_sees_only_the_runs_they_may_read() {
    let w = world();
    let other = tempfile::tempdir().unwrap();
    seed(&w, "r1", w.repo.path(), Some("p1"), &[]).await;
    seed(&w, "r2", other.path(), Some("p2"), &[]).await;
    run_dir(w.repo.path(), "r1", 10, 0);
    run_dir(other.path(), "r2", 10, 0);
    w.runs.measure_disk_footprints().await;
    *w.host.refuse_reads_in.lock().unwrap() = vec!["p2".into()];

    let health = w
        .runs
        .read_disk_health(&Actor::LocalOperator, DiskThresholds::default())
        .await;
    let ids: Vec<String> = health.runs.unwrap().into_iter().map(|r| r.run_id).collect();
    assert_eq!(ids, ["r1"]);
}

#[tokio::test]
async fn a_requested_measurement_wakes_the_loop() {
    let w = world();
    let runs = w.runs.clone();
    let waiter = tokio::spawn(async move { runs.disk_measure_requested().await });
    tokio::task::yield_now().await;
    w.runs.request_disk_measure();
    tokio::time::timeout(std::time::Duration::from_secs(5), waiter)
        .await
        .expect("the request wakes the loop")
        .unwrap();
}

#[tokio::test]
async fn reading_the_disk_health_records_no_operation_applied() {
    let w = world();
    // An extension that allows everything but is asked (not `allows_everything`).
    *w.host.refuse_reads_in.lock().unwrap() = vec!["nowhere".into()];
    let (health, applied) = pdo_kernel::applied::scope(
        w.runs
            .read_disk_health(&Actor::LocalOperator, DiskThresholds::default()),
    )
    .await;
    assert!(
        health.filesystems.is_some(),
        "the administrator sees the figures"
    );
    assert!(applied.is_empty(), "a read is not an update: {applied:?}");
    assert!(w
        .host
        .asked
        .lock()
        .unwrap()
        .iter()
        .any(|(_, op)| op.resource == pdo_kernel::ResourceKind::InstanceSettings));
}
