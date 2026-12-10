//! The outputs of a live Tentative relayed into the daemon's mirror
//! (CORE-505): written on Runner A, they come back on Runner B at a relaunch;
//! the ones the agent removed go, and the completion keeps the mirror's
//! outputs (every port folder of the iteration, `live/` aside) equal to what
//! it carries.

use super::fake::*;
use super::seed::{apply_seeds, artifacts, launch, on_runner, put, read, RUN};
use crate::adapters::files;
use crate::domain::contract::{AttemptKey, FileBlob, FromRunner, RunnerEvent, Sequenced};

const OUT: &str = "n/iter-1/out/output.md";
const SHOT: &str = "n/iter-1/shots/proof.png";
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
/// relayed folder (the iteration's, for the outputs).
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
    put(
        &on_runner(a.path(), SHOT),
        "an image port's file written on A",
    );
    put(&on_runner(a.path(), LIVE), "live written on A");
    let out = files::gzip_blob(&on_runner(a.path(), OUT), "out/output.md").unwrap();
    let shot = files::gzip_blob(&on_runner(a.path(), SHOT), "shots/proof.png").unwrap();
    let live = files::gzip_blob(&on_runner(a.path(), LIVE), "status.md").unwrap();
    outputs_changed(&w, 2, vec![out, shot], vec![]);
    live_artifacts(&w, 3, vec![live]);

    let mirror = artifacts(&w);
    assert_eq!(read(&mirror.join(OUT)), "out written on A");
    assert_eq!(
        read(&mirror.join(SHOT)),
        "an image port's file written on A"
    );
    assert_eq!(read(&mirror.join(LIVE)), "live written on A");

    // A is lost: the relaunch on B (an empty disk) is seeded from the mirror.
    let seen = w.end.requests.lock().unwrap().len();
    launch(&w).await.unwrap();
    assert!(apply_seeds(&w, b.path(), seen) >= 1);
    assert_eq!(
        std::fs::read(on_runner(b.path(), OUT)).unwrap(),
        std::fs::read(on_runner(a.path(), OUT)).unwrap()
    );
    assert_eq!(
        std::fs::read(on_runner(b.path(), SHOT)).unwrap(),
        std::fs::read(on_runner(a.path(), SHOT)).unwrap(),
        "every output port comes back, not only `out/`"
    );
    assert_eq!(read(&on_runner(b.path(), LIVE)), "live written on A");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_output_the_agent_removed_leaves_the_mirror_and_none_escapes_the_outputs() {
    let w = world();
    assigned(&w, RUN);
    launch(&w).await.unwrap();
    let mirror = artifacts(&w);
    outputs_changed(&w, 1, vec![blob("shots/old.png", "draft")], vec![]);
    assert_eq!(read(&mirror.join("n/iter-1/shots/old.png")), "draft");

    outputs_changed(&w, 2, vec![], vec!["shots/old.png".into()]);
    assert!(!mirror.join("n/iter-1/shots/old.png").exists());

    // `live/` is not among the outputs, nor is what leaves the iteration.
    outputs_changed(
        &w,
        3,
        vec![
            blob("live/x.md", "sneaky"),
            blob("../m/iter-1/out/x.md", "sneaky"),
        ],
        vec![],
    );
    assert!(!mirror.join("n/iter-1/live/x.md").exists());
    assert!(!mirror.join("m/iter-1/out/x.md").exists());
    put(&mirror.join("n/iter-1/live/kept.md"), "live");
    put(&mirror.join("m/iter-1/out/kept.md"), "another node");
    outputs_changed(
        &w,
        4,
        vec![],
        vec!["live/kept.md".into(), "../m/iter-1/out/kept.md".into()],
    );
    assert!(mirror.join("n/iter-1/live/kept.md").exists());
    assert!(mirror.join("m/iter-1/out/kept.md").exists());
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
        vec![
            blob("out/output.md", "v1"),
            blob("out/gone.md", "deleted later"),
            blob("shots/gone.png", "deleted later"),
        ],
        vec![],
    );
    assert!(mirror.join("n/iter-1/out/gone.md").exists());
    put(&mirror.join("n/iter-1/live/status.md"), "live");
    put(&mirror.join("n/iter-1/__override__/in/output.md"), "given");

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
    assert!(!mirror.join("n/iter-1/shots/gone.png").exists());
    assert!(
        mirror.join("n/iter-1/live/status.md").exists(),
        "`live/` is not an output"
    );
    assert!(mirror.join("n/iter-1/__override__/in/output.md").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_completion_without_any_file_prunes_nothing() {
    let w = world();
    assigned(&w, RUN);
    launch(&w).await.unwrap();
    outputs_changed(&w, 1, vec![blob("out/output.md", "kept")], vec![]);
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
