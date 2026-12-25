//! A file imported into a running node whose session works on a Runner an
//! extension provides (CORE-715):
//!
//! - the `201` comes once the file is on the Runner, at the path it names,
//!   where the agent reads it while its session runs, out of git's sight;
//! - a file the link does not carry (over 8 MiB) is refused by name before
//!   anything is written;
//! - a Runner that refuses the files, or cannot be reached, refuses the
//!   import with its cause and leaves nothing on the daemon; the same import
//!   again takes the same name, over what the failed one left there.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::flow::git;
use crate::node_import::import;
use crate::provided_runner::{
    agent_fixture, create_run, runner_worktree, wait_node, worktree, Fixture,
};
use crate::provided_runner_tentative::wait_file;
use crate::test_extension::runners::{RUNNER, RUNNER_NAME};

const ATTACHMENTS: &str = ".pdo/artifacts/_attachments";

/// An agent that waits for the path of an import, relative to its working
/// directory, and copies the file it names.
const READS_THE_IMPORT: &str = "echo up > agent.up; \
     while [ ! -s ASK ]; do sleep 0.1; done; \
     cat \"$(cat ASK)\" > agent.tmp; mv agent.tmp agent.read; sleep 600";

/// The Run of [`READS_THE_IMPORT`], its agent up, and its worktree on the
/// Runner.
async fn running() -> (Fixture, String, PathBuf) {
    let f = agent_fixture(READS_THE_IMPORT).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    wait_file(&clone.join("agent.up")).await;
    (f, run_id, clone)
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The refusal `error` said `body`, and nothing of the import stayed on the
/// daemon.
fn assert_nothing_imported(f: &Fixture, run_id: &str, body: &Value, error: &str) -> String {
    assert_eq!(body["error"], error, "{body}");
    let message = body["message"].as_str().unwrap().to_string();
    assert!(message.ends_with("; nothing imported"), "{message}");
    let left = worktree(&f.daemon, run_id).join(ATTACHMENTS);
    assert!(!left.exists(), "left: {:?}", names_in(&left));
    message
}

#[tokio::test]
async fn an_imported_file_is_readable_by_the_agent_on_its_runner_once_the_import_answers() {
    let (f, run_id, clone) = running().await;

    let (status, body) = import(
        &f.daemon,
        &run_id,
        "w",
        &[
            ("capture 1.png", b"seen".to_vec()),
            // Two batches of the link at least.
            ("large.bin", vec![7; 5 * 1024 * 1024]),
        ],
    )
    .await;
    assert_eq!(status, 201, "{body}");
    let path = body["files"][0]["path"].as_str().unwrap();
    assert_eq!(path, format!("{ATTACHMENTS}/w/capture 1.png"));
    // At once: the answer comes after the files.
    assert_eq!(std::fs::read(clone.join(path)).unwrap(), b"seen");
    let large = clone.join(body["files"][1]["path"].as_str().unwrap());
    assert_eq!(std::fs::metadata(large).unwrap().len(), 5 * 1024 * 1024);

    std::fs::write(clone.join("ASK"), path).unwrap();
    assert_eq!(wait_file(&clone.join("agent.read")).await, "seen");

    let seen = git(&clone, &["status", "--porcelain", "--untracked-files=all"]);
    assert!(!seen.contains("_attachments"), "{seen}");

    // The daemon keeps its copy, and a taken name is suffixed on both sides.
    let (status, body) = import(
        &f.daemon,
        &run_id,
        "w",
        &[("capture 1.png", b"again".to_vec())],
    )
    .await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["files"][0]["name"], "capture 1-1.png");
    for side in [clone, worktree(&f.daemon, &run_id)] {
        let dir = side.join(ATTACHMENTS).join("w");
        assert_eq!(std::fs::read(dir.join("capture 1.png")).unwrap(), b"seen");
        assert_eq!(
            std::fs::read(dir.join("capture 1-1.png")).unwrap(),
            b"again"
        );
    }
}

#[tokio::test]
async fn a_file_the_link_does_not_carry_is_refused_by_name_and_nothing_is_written() {
    let (f, run_id, clone) = running().await;
    let limit = 8 * 1024 * 1024;

    let (status, body) = import(
        &f.daemon,
        &run_id,
        "w",
        &[
            ("small.txt", b"x".to_vec()),
            ("walkthrough.mp4", vec![7; limit + 1]),
        ],
    )
    .await;
    assert_eq!(status, 413, "{body}");
    let message = assert_nothing_imported(&f, &run_id, &body, "file_too_large_for_runner");
    assert_eq!(
        message,
        format!(
            "`walkthrough.mp4` is over the 8 MB a file can weigh to reach the Runner \
             `{RUNNER_NAME}`; nothing imported"
        )
    );
    assert!(!clone.join(ATTACHMENTS).exists());

    // At the limit, it goes.
    let (status, body) = import(&f.daemon, &run_id, "w", &[("max.bin", vec![7; limit])]).await;
    assert_eq!(status, 201, "{body}");
}

#[tokio::test]
async fn an_import_its_runner_refused_leaves_nothing_and_passes_again_under_the_same_name() {
    let (f, run_id, clone) = running().await;
    // A file where the node's folder goes: the Runner cannot write there.
    let folder = clone.join(ATTACHMENTS).join("w");
    std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
    std::fs::write(&folder, "in the way").unwrap();

    let file = [("shot.png", b"the new one".to_vec())];
    let (status, body) = import(&f.daemon, &run_id, "w", &file).await;
    assert_eq!(status, 502, "{body}");
    let message = assert_nothing_imported(&f, &run_id, &body, "runner_unreachable");
    assert!(
        message.starts_with(&format!(
            "the Runner `{RUNNER_NAME}` did not take the files ("
        )),
        "{message}"
    );

    // What a send given up on may have left there is replaced.
    std::fs::remove_file(&folder).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("shot.png"), "the one given up on").unwrap();
    let (status, body) = import(&f.daemon, &run_id, "w", &file).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["files"][0]["name"], "shot.png");
    assert_eq!(
        std::fs::read(folder.join("shot.png")).unwrap(),
        b"the new one"
    );
}

#[tokio::test]
async fn an_import_for_a_runner_that_cannot_be_reached_says_so_and_writes_nothing() {
    let (f, run_id, clone) = running().await;
    f.control.runners.disconnect(RUNNER);

    let (status, body) = import(&f.daemon, &run_id, "w", &[("a.png", b"x".to_vec())]).await;
    assert_eq!(status, 502, "{body}");
    let message = assert_nothing_imported(&f, &run_id, &body, "runner_unreachable");
    assert!(
        message.contains(&format!("cannot reach the Runner `{RUNNER_NAME}`")),
        "{message}"
    );
    assert!(!clone.join(ATTACHMENTS).exists());
}
