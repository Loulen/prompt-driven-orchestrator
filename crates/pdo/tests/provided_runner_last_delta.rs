//! The last delta of a Tentative on a Runner an extension provides
//! (CORE-581): the Fin de nœud ships the transcript while the session still
//! runs, so what the harness writes after `pdo complete` returned (its
//! result) came too late for it. Once the session stopped, the Runner sends
//! what the file gained, and the daemon adds it to its mirror once.
//!
//! - the line the session writes after `pdo complete` reaches the mirror,
//!   which ends identical to the Runner's file;
//! - a message the tail replays counts once in the Run's cost.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::common::TestDaemon;
use crate::provided_runner::{agent_fixture, create_run, runner_worktree, wait_node, worktree};

/// The tail of the agent session on the Runner: waits for `GO`, completes,
/// then writes `TAIL` at the end of the transcript `TARGET` names (what the
/// harness writes once `pdo complete` answered), and keeps its session.
const COMPLETE_THEN_WRITE: &str = "while [ ! -f GO ]; do sleep 0.2; done; pdo complete; \
     cat TAIL >> \"$(cat TARGET)\"; sleep 600";

/// One assistant message of 1 MTok of opus input: $5.
fn five_dollars(id: &str) -> String {
    format!(
        "{{\"type\":\"assistant\",\"requestId\":\"r-{id}\",\"message\":{{\"id\":\"{id}\",\
         \"model\":\"claude-opus-4-8\",\"usage\":{{\"input_tokens\":1000000,\"output_tokens\":0}}}}}}\n"
    )
}

/// The result of `pdo complete`, as the harness writes it.
const RESULT: &str = "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\
     \"tool_result\",\"tool_use_id\":\"t1\",\"content\":\"node completed\"}]}}\n";

async fn cost(daemon: &TestDaemon, run_id: &str) -> Option<f64> {
    daemon.get_json(&format!("/runs/{run_id}")).await["cost"]["usd"].as_f64()
}

#[tokio::test]
async fn what_the_session_writes_after_pdo_complete_reaches_the_mirror_once() {
    let f = agent_fixture(COMPLETE_THEN_WRITE).await;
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
    std::fs::write(&file, five_dollars("a")).unwrap();

    // After `pdo complete`: its result, a replay of message `a` (counted
    // once) and a new message `b`.
    let tail = format!("{RESULT}{}{}", five_dollars("a"), five_dollars("b"));
    std::fs::write(clone.join("TAIL"), &tail).unwrap();
    std::fs::write(clone.join("TARGET"), file.to_string_lossy().as_bytes()).unwrap();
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
    let whole = format!("{}{tail}", five_dollars("a"));
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let read = std::fs::read_to_string(&mirrored).unwrap_or_default();
        if read == whole {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the mirror holds {read:?}, expected the Runner's file {whole:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), whole);
    assert!(
        whole.lines().any(|l| l.contains("node completed")),
        "the result of pdo complete is in the mirror"
    );
    assert_eq!(
        cost(&f.daemon, &run_id).await,
        Some(10.0),
        "message `a` counts once"
    );
}
