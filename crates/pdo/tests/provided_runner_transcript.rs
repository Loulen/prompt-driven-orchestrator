//! The Relais de transcript (CORE-439): the transcript of a node on a Runner
//! an extension provides reads from the daemon while the node runs, not only
//! once its Fin de nœud came back.
//!
//! - an interactive node that waits on the Runner: its transcript page lists
//!   what the session wrote;
//! - the link cut while the session writes, then back: what followed arrives,
//!   in order, without a hole or a duplicate;
//! - a file rewritten shorter is taken from its start;
//! - the Fin de nœud leaves the mirror identical to the Runner's file.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::flow::post_json;
use crate::common::TestDaemon;
use crate::provided_runner::{agent_fixture, create_run, runner_worktree, wait_node, worktree};
use crate::test_extension::runners::RUNNER;

/// The tail of the agent session on the Runner: waits for `GO`, completes,
/// keeps its session.
const WAIT_THEN_COMPLETE: &str = "while [ ! -f GO ]; do sleep 0.2; done; pdo complete; sleep 600";

fn message(n: usize) -> String {
    format!(
        "{{\"type\":\"assistant\",\"uuid\":\"a{n}\",\"timestamp\":\"2026-12-04T10:00:0{}Z\",\
         \"message\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":\"message {n}\"}}]}}}}\n",
        n % 10
    )
}

/// The texts of the node's transcript page, as the daemon reads it.
async fn texts(daemon: &TestDaemon, run_id: &str) -> Vec<String> {
    let page: Value = daemon
        .get_json(&format!(
            "/runs/{run_id}/nodes/w/transcript?iter=1&after=0&limit=200"
        ))
        .await;
    page["entries"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|e| e["text"].as_str().map(String::from))
        .collect()
}

/// Until the daemon's page reads `expected`, or fail with what it read.
async fn until_read(daemon: &TestDaemon, run_id: &str, expected: &[String], what: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let read = texts(daemon, run_id).await;
        if read == expected {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{what}: the daemon reads {read:?}, expected {expected:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn expected(range: std::ops::RangeInclusive<usize>) -> Vec<String> {
    range.map(|n| format!("message {n}")).collect()
}

// Several threads: during the cut, the daemon waits for replies that never come, each on the
// thread that asked. On a loaded machine, that froze the test's single thread for 40 to 80 s.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_transcript_of_a_node_on_the_runner_reads_while_it_runs_and_ends_identical() {
    let f = agent_fixture(WAIT_THEN_COMPLETE).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    let project: PathBuf = f
        .daemon
        .repo_root()
        .join("runner-home/.claude/projects")
        .join(pdo_harness::claude_transcript::encode_working_dir(&clone));
    std::fs::create_dir_all(&project).unwrap();
    let file = project.join(format!("{sid}.jsonl"));
    let append = |from: usize, to: usize| {
        use std::io::Write;
        let mut out = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file)
            .unwrap();
        for n in from..=to {
            out.write_all(message(n).as_bytes()).unwrap();
        }
    };

    // The node waits on the Runner: what its session wrote reads already.
    append(1, 2);
    until_read(&f.daemon, &run_id, &expected(1..=2), "while the node waits").await;
    let run = f.daemon.get_json(&format!("/runs/{run_id}")).await;
    assert_eq!(run["nodes"]["w"]["status"], "running", "{run:#}");

    // The link cut while the session writes, then back: nothing lost, nothing
    // twice. Cut through the test extension's route, as a Feature Path does.
    let route = format!("/ext/test/runners/{RUNNER}/cut");
    let cut = |on: bool| post_json(&f.daemon, &route, json!({ "cut": on }));
    assert_eq!(
        cut(true).await,
        (200, json!({ "runner": RUNNER, "cut": true }))
    );
    append(3, 4);
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(cut(false).await.0, 200);
    let (status, _) = post_json(
        &f.daemon,
        "/ext/test/runners/nobody/cut",
        json!({ "cut": true }),
    )
    .await;
    assert_eq!(status, 404, "a Runner never started has no link to cut");
    append(5, 5);
    until_read(&f.daemon, &run_id, &expected(1..=5), "after the cut").await;

    // A file rewritten shorter is taken from its start.
    std::fs::write(&file, message(1)).unwrap();
    until_read(&f.daemon, &run_id, &expected(1..=1), "after a rewrite").await;
    append(2, 6);
    until_read(&f.daemon, &run_id, &expected(1..=6), "after the rewrite").await;

    // The Fin de nœud: the mirror is the Runner's file, byte for byte.
    append(7, 7);
    let out = clone.join(".pdo/artifacts/w/iter-1/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("output.md"), "done\n").unwrap();
    std::fs::write(clone.join("GO"), "").unwrap();
    wait_node(&f.daemon, &run_id, "w", "completed").await;
    let mirrored = f
        .daemon
        .repo_root()
        .join(".pdo/runs")
        .join(&run_id)
        .join("transcripts")
        .join(pdo_harness::claude_transcript::encode_working_dir(
            &worktree(&f.daemon, &run_id),
        ))
        .join(format!("{sid}.jsonl"));
    assert_eq!(
        std::fs::read(&mirrored).unwrap(),
        std::fs::read(&file).unwrap()
    );
    until_read(
        &f.daemon,
        &run_id,
        &expected(1..=7),
        "after the Fin de nœud",
    )
    .await;
}
