//! The outputs of a live Tentative relayed into the daemon's mirror
//! (CORE-505): written on Runner A, they come back on Runner B at a relaunch;
//! the ones the agent removed go, and the completion keeps the mirror's
//! `out/` equal to what it carries.

use super::fake::*;
use super::seed::{apply_seeds, artifacts, launch, on_runner, put, read, RUN};
use crate::adapters::files;
use crate::domain::contract::{AttemptKey, FileBlob, FromRunner, RunnerEvent, Sequenced};

const OUT: &str = "n/iter-1/out/output.md";
const LIVE: &str = "n/iter-1/live/status.md";

fn key() -> AttemptKey {
    AttemptKey::new(RUN, "n", 1, 1)
}

fn outputs_changed(w: &World, seq: u64, files: Vec<FileBlob>, removed: Vec<String>) {
    w.end.send_from_runner(FromRunner::Event(Sequenced {
        seq,
        event: RunnerEvent::OutputsChanged {
            key: key(),
            files,
            removed,
        },
    }));
}

fn live_artifacts(w: &World, seq: u64, files: Vec<FileBlob>) {
    w.end.send_from_runner(FromRunner::Event(Sequenced {
        seq,
        event: RunnerEvent::LiveArtifacts {
            key: key(),
            files,
            removed: vec![],
        },
    }));
}

/// A blob of `text`, as the Runner sends it: its path relative to the
/// relayed folder.
fn blob(path: &str, text: &str) -> FileBlob {
    FileBlob {
        path: path.into(),
        bytes: files::gzip(text.as_bytes()),
        gzip: true,
        link: None,
        overwrite: true,
        dir: false,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn outputs_written_on_runner_a_before_its_loss_come_back_on_runner_b() {
    let w = world();
    assigned(&w, RUN);
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    launch(&w).await.unwrap();
    apply_seeds(&w, a.path(), 0);

    put(&on_runner(a.path(), OUT), "out written on A");
    put(&on_runner(a.path(), LIVE), "live written on A");
    let out = files::gzip_blob(&on_runner(a.path(), OUT), "output.md").unwrap();
    let live = files::gzip_blob(&on_runner(a.path(), LIVE), "status.md").unwrap();
    outputs_changed(&w, 2, vec![out], vec![]);
    live_artifacts(&w, 3, vec![live]);

    let mirror = artifacts(&w);
    assert_eq!(read(&mirror.join(OUT)), "out written on A");
    assert_eq!(read(&mirror.join(LIVE)), "live written on A");

    // A is lost: the relaunch on B (an empty disk) is seeded from the mirror.
    let seen = w.end.requests.lock().unwrap().len();
    launch(&w).await.unwrap();
    assert!(apply_seeds(&w, b.path(), seen) >= 1);
    assert_eq!(
        std::fs::read(on_runner(b.path(), OUT)).unwrap(),
        std::fs::read(on_runner(a.path(), OUT)).unwrap()
    );
    assert_eq!(read(&on_runner(b.path(), LIVE)), "live written on A");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_output_the_agent_removed_leaves_the_mirror_and_none_escapes_out() {
    let w = world();
    assigned(&w, RUN);
    launch(&w).await.unwrap();
    let mirror = artifacts(&w);
    outputs_changed(&w, 1, vec![blob("old.md", "draft")], vec![]);
    assert_eq!(read(&mirror.join("n/iter-1/out/old.md")), "draft");

    outputs_changed(&w, 2, vec![], vec!["old.md".into()]);
    assert!(!mirror.join("n/iter-1/out/old.md").exists());

    // A path that leaves `out/` is refused, the batch with it.
    outputs_changed(&w, 3, vec![blob("../live/x.md", "sneaky")], vec![]);
    assert!(!mirror.join("n/iter-1/live/x.md").exists());
    put(&mirror.join("n/iter-1/live/kept.md"), "live");
    outputs_changed(&w, 4, vec![], vec!["../live/kept.md".into()]);
    assert!(mirror.join("n/iter-1/live/kept.md").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_completion_prunes_the_relayed_outputs_it_no_longer_carries() {
    let w = world();
    assigned(&w, RUN);
    launch(&w).await.unwrap();
    let mirror = artifacts(&w);
    outputs_changed(
        &w,
        1,
        vec![blob("output.md", "v1"), blob("gone.md", "deleted later")],
        vec![],
    );
    assert!(mirror.join("n/iter-1/out/gone.md").exists());

    // What the Runner's completion ships: the whole iteration, relative to
    // its workspace root, a note in place of an output too large.
    let iter = format!(".pdo/runs/{RUN}/worktree/.pdo/artifacts/n/iter-1");
    let shipped = |rel: &str, text: &str| FileBlob {
        path: format!("{iter}/{rel}"),
        ..blob("", text)
    };
    let completion = Sequenced {
        seq: 2,
        event: RunnerEvent::CompletionRequested {
            key: key(),
            call: None,
            files: vec![
                shipped("out/output.md", "v2"),
                shipped("out/big.bin.not-shipped.md", "too large"),
            ],
        },
    };
    w.registry.apply_completion(&completion).await;

    assert_eq!(read(&mirror.join("n/iter-1/out/output.md")), "v2");
    assert!(mirror.join("n/iter-1/out/big.bin.not-shipped.md").exists());
    assert!(
        !mirror.join("n/iter-1/out/gone.md").exists(),
        "an output removed after its last relay is pruned at the completion"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_completion_without_any_file_prunes_nothing() {
    let w = world();
    assigned(&w, RUN);
    launch(&w).await.unwrap();
    outputs_changed(&w, 1, vec![blob("output.md", "kept")], vec![]);
    let completion = Sequenced {
        seq: 2,
        event: RunnerEvent::CompletionRequested {
            key: key(),
            call: None,
            files: vec![],
        },
    };
    w.registry.apply_completion(&completion).await;
    assert_eq!(read(&artifacts(&w).join(OUT)), "kept");
}
