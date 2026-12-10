//! A seed larger than a frame of the link goes in several `Seed`s, each under
//! the frame limit, and a frame over it is refused unsent: the link, which
//! breaks on such a frame as a WebSocket transport's does, stays up
//! (CORE-504, ADR-0114 §29).

use std::path::Path;

use pdo_workspace::adapters::fs::injected_ledger;

use super::fake::*;
use super::seed::{apply_seeds, artifacts, launch, on_runner, put, read, worktree, A_OUT, RUN};
use crate::application::Runner;
use crate::domain::contract::{AttemptKey, FileBlob, RunnerRequest};

const MIB: usize = 1024 * 1024;

fn put_bytes(path: &Path, len: usize, fill: u8) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, vec![fill; len]).unwrap();
}

/// 3 × 6 MiB and 200 small artifacts: more than one frame carries.
fn heavy_artifacts(w: &World) -> Vec<String> {
    let mut written = Vec::new();
    for i in 0..3 {
        let rel = format!("A/iter-{i}/out/capture.bin");
        put_bytes(&artifacts(w).join(&rel), 6 * MIB, i as u8);
        written.push(rel);
    }
    for i in 0..200 {
        let rel = format!("B/iter-1/out/note-{i:03}.md");
        put(&artifacts(w).join(&rel), &format!("note {i}"));
        written.push(rel);
    }
    written
}

fn seeds_sent(w: &World, from: usize) -> usize {
    w.end.requests.lock().unwrap()[from..]
        .iter()
        .filter(|r| matches!(r, RunnerRequest::Seed { .. }))
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn artifacts_larger_than_a_frame_reach_the_runner_in_several_seeds() {
    let w = world();
    assigned(&w, RUN);
    let runner = tempfile::tempdir().unwrap();
    let written = heavy_artifacts(&w);

    launch(&w).await.unwrap();

    assert_eq!(*w.end.broken.lock().unwrap(), 0, "no frame broke the link");
    assert!(seeds_sent(&w, 0) >= 5, "{} seeds", seeds_sent(&w, 0));
    apply_seeds(&w, runner.path(), 0);
    for rel in &written {
        let daemon = std::fs::metadata(artifacts(&w).join(rel)).unwrap().len();
        let on_runner = std::fs::metadata(on_runner(runner.path(), rel))
            .unwrap()
            .len();
        assert_eq!(on_runner, daemon, "{rel}");
    }
    assert!(w
        .end
        .requests
        .lock()
        .unwrap()
        .iter()
        .any(|r| matches!(r, RunnerRequest::LaunchNode(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_injection_among_heavy_artifacts_overwrites_once_every_batch_is_taken() {
    let w = world();
    assigned(&w, RUN);
    let runner = tempfile::tempdir().unwrap();
    heavy_artifacts(&w);
    put(&on_runner(runner.path(), A_OUT), "OLD from A");
    put(&artifacts(&w).join(A_OUT), "NEW injected");
    injected_ledger::record(&worktree(&w), Path::new(A_OUT)).unwrap();

    // The Runner takes the first batch, then refuses: the injection waits.
    *w.end.seeds_before_refusal.lock().unwrap() = Some(1);
    assert!(launch(&w).await.is_err());
    assert_eq!(seeds_sent(&w, 0), 2, "the batches stop at the refusal");
    assert_eq!(
        injected_ledger::pending(&worktree(&w))
            .into_keys()
            .collect::<Vec<_>>(),
        [A_OUT]
    );

    *w.end.seeds_before_refusal.lock().unwrap() = None;
    let seen = w.end.requests.lock().unwrap().len();
    launch(&w).await.unwrap();
    apply_seeds(&w, runner.path(), seen);
    assert_eq!(read(&on_runner(runner.path(), A_OUT)), "NEW injected");
    assert!(injected_ledger::pending(&worktree(&w)).is_empty());
    assert_eq!(*w.end.broken.lock().unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_frame_over_the_limit_is_refused_unsent_and_the_link_stays_up() {
    let w = world();
    let remote =
        super::super::RemoteRunner::new(pdo_extension_api::RunnerId::new("r1"), w.wiring.clone());
    let oversized = RunnerRequest::Seed {
        run_id: RUN.into(),
        skills: None,
        files: vec![FileBlob {
            path: "huge.bin".into(),
            bytes: vec![1; 13 * MIB],
            gzip: false,
            link: None,
            overwrite: false,
            dir: false,
        }],
    };
    let r = remote.clone();
    let err = tokio::task::spawn_blocking(move || {
        r.request(oversized, std::time::Duration::from_secs(5))
    })
    .await
    .unwrap()
    .unwrap_err()
    .to_string();
    assert!(err.contains("exceeds") && err.contains("not sent"), "{err}");
    assert_eq!(seeds_sent(&w, 0), 0, "nothing was sent");
    assert_eq!(*w.end.broken.lock().unwrap(), 0, "the link was not broken");

    // Another request on the same link goes through, without a new opening.
    let r = remote.clone();
    tokio::task::spawn_blocking(move || {
        r.request(
            RunnerRequest::Inventory { candidates: vec![] },
            std::time::Duration::from_secs(5),
        )
    })
    .await
    .unwrap()
    .unwrap();
    let hellos = w
        .end
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|r| matches!(r, RunnerRequest::Hello(_)))
        .count();
    assert_eq!(hellos, 1, "the link stayed open");
}

#[tokio::test(flavor = "multi_thread")]
async fn files_provisioned_beyond_a_frame_are_shipped_in_batches() {
    use crate::application::workspaces::Workspaces;
    use pdo_workspace::domain::provisioning::{
        ProvisioningEntry, ProvisioningMode, ProvisioningPlan, ProvisioningScope,
    };
    let w = world();
    assigned(&w, RUN);
    let wt = worktree(&w);
    let mut entries = Vec::new();
    for i in 0..4 {
        let rel = format!("fixtures/data-{i}.bin");
        put_bytes(&wt.join(&rel), 5 * MIB, i as u8);
        entries.push(ProvisioningEntry {
            relative_path: rel.clone(),
            mode: ProvisioningMode::Copy,
            origin_scope: ProvisioningScope::Run,
            pattern: rel,
            provided_by_git: false,
        });
    }
    let plan = ProvisioningPlan {
        entries,
        ..Default::default()
    };
    let registry = w.registry.clone();
    let repo = w.repo.path().to_path_buf();
    tokio::task::spawn_blocking(move || registry.provision_missing(&repo, &wt, &plan))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(seeds_sent(&w, 0), 4, "one batch per 5 MiB file");
    assert_eq!(*w.end.broken.lock().unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_reply_too_large_for_a_frame_ends_the_call_with_an_error() {
    use crate::domain::contract::{AgentCall, FromRunner, ToRunner};
    let w = world();
    assigned(&w, RUN);
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || {
        let _ = registry.inventory(&[(AttemptKey::new(RUN, "n", 1, 1), "s".into())]);
    })
    .await
    .unwrap();
    // The echoing API answers with the path: larger than a frame.
    w.end.send_from_runner(FromRunner::AgentCall(AgentCall {
        id: 9,
        method: "GET".into(),
        path: "x".repeat(17 * MIB),
        headers: vec![],
        body: vec![],
    }));
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let answered = w.end.others.lock().unwrap().iter().any(|m| {
            matches!(m, ToRunner::AgentReply(r) if r.id == 9 && r.status == 502
                && String::from_utf8_lossy(&r.body).contains("exceeds"))
        });
        if answered {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "no error reply");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(*w.end.broken.lock().unwrap(), 0, "the link was not broken");
}
