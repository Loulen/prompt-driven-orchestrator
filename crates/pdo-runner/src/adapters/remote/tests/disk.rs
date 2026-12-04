//! The disk of a provided Runner across the link (protocol 3): the *Purge des
//! caches* of a Run there, and the *Santé du disque* its heartbeat carries; a
//! Runner of protocol 2 still links, without them.

use pdo_extension_api::RunnerId;

use super::fake::*;
use crate::domain::contract::{FromRunner, RunnerEvent, RunnerRequest, Sequenced};
use crate::domain::disk::{DiskReport, FilesystemUsage};

const RUN: &str = "20261204-000001-abc0001";

fn purge_requests(w: &World) -> usize {
    w.end
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|r| matches!(r, RunnerRequest::PurgeCaches { .. }))
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_caches_of_a_run_are_purged_on_its_provided_runner() {
    let w = world();
    assigned(&w, RUN);
    let registry = w.registry.clone();
    let purge = tokio::task::spawn_blocking(move || registry.purge_caches(RUN))
        .await
        .unwrap()
        .expect("the Run is on a provided Runner");
    assert!(purge.done, "{purge:?}");
    assert_eq!(purge.runner, "r1");
    assert_eq!(purge.report.bytes_freed, 42);
    assert_eq!(purge_requests(&w), 1);
    // Every frame after the opening speaks the version the link settled on.
    let stamps = w.end.stamps.lock().unwrap().clone();
    assert_eq!(
        stamps.first(),
        Some(&crate::domain::contract::OLDEST_PROTOCOL)
    );
    assert_eq!(stamps.last(), Some(&crate::PROTOCOL_VERSION));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_of_protocol_2_links_and_its_purge_is_recorded_as_not_done() {
    let w = world();
    *w.end.protocol.lock().unwrap() = Some(2);
    assigned(&w, RUN);
    let registry = w.registry.clone();
    let purge = tokio::task::spawn_blocking(move || registry.purge_caches(RUN))
        .await
        .unwrap()
        .unwrap();
    assert!(!purge.done);
    assert!(
        purge.reason.as_deref().unwrap().contains("protocol 2"),
        "{purge:?}"
    );
    assert_eq!(purge_requests(&w), 0, "nothing it cannot read is sent");
    assert!(
        w.end.stamps.lock().unwrap().iter().all(|p| *p == 2),
        "every frame is readable by a Runner of protocol 2"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_on_the_embedded_runner_has_no_provided_purge() {
    let w = world();
    *w.end.assign_to.lock().unwrap() = None;
    assert_eq!(w.registry.purge_caches(RUN), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreachable_runner_records_its_purge_as_not_done() {
    let w = world();
    assigned(&w, RUN);
    *w.end.reachable.lock().unwrap() = false;
    let registry = w.registry.clone();
    let purge = tokio::task::spawn_blocking(move || registry.purge_caches(RUN))
        .await
        .unwrap()
        .unwrap();
    assert!(!purge.done);
    assert!(purge.reason.unwrap().contains("cannot reach"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_disk_a_runner_reports_with_its_heartbeat_is_kept_with_its_age() {
    let w = world();
    assigned(&w, RUN);
    let registry = w.registry.clone();
    // Open the link (the purge goes through it).
    tokio::task::spawn_blocking(move || registry.provided_for(RUN).unwrap().purge_caches(RUN))
        .await
        .unwrap();
    let before = w.registry.provided_disks();
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].report, None);
    let report = DiskReport {
        filesystems: vec![FilesystemUsage {
            mount: "/data".into(),
            total_bytes: 100,
            available_bytes: 5,
            used_bytes: 95,
        }],
        runs: vec![],
        measured_at: Some("2026-12-04T12:00:00.000Z".into()),
    };
    w.end.send_from_runner(FromRunner::Event(Sequenced {
        seq: 9,
        event: RunnerEvent::DiskReport(report.clone()),
    }));
    let disks = w.registry.provided_disks();
    assert_eq!(disks[0].runner, "r1");
    assert_eq!(disks[0].report.as_ref(), Some(&report));
    assert!(disks[0].received_at.is_some());
    assert!(disks[0].age.unwrap() < std::time::Duration::from_secs(5));
    assert!(!disks[0].lost);
    w.registry.mark_lost(&RunnerId::new("r1"), "gone");
    assert!(w.registry.provided_disks()[0].lost);
}
