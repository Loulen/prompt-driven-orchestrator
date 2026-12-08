//! `recover_node` of a node that ran on a Runner an extension provides
//! (CORE-401): while that Runner is still connected, the core asks it where
//! the conversation is and resumes the same harness session there, in the
//! Runner's clone; with no conversation on the Runner, the node restarts and
//! says why. A Runner lost keeps its own path (`provided_runner.rs`).

use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use crate::provided_runner::{
    agent_fixture, create_run, events, runner_worktree, wait_for, wait_node, worktree,
};

/// The tail of the agent session on the Runner. Launched: waits for `DIE`,
/// leaves `died` in its working directory and exits 3. Re-entered in that
/// same directory: writes its output and completes.
const DIES_THEN_COMPLETES_WHEN_RESUMED: &str = "if [ -f died ]; then \
     mkdir -p .pdo/artifacts/w/iter-1/out; echo resumed > .pdo/artifacts/w/iter-1/out/output.md; \
     pdo complete; sleep 600; \
     else while [ ! -f DIE ]; do sleep 0.2; done; touch died; exit 3; fi";

/// The conversation `sid` of the session that runs in `clone`, written where
/// `claude` writes it on the Runner (its `$HOME`).
fn write_conversation(runner_home: &Path, clone: &Path, sid: &str) {
    let project = runner_home
        .join(".claude/projects")
        .join(pdo_harness::claude_transcript::encode_working_dir(clone));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join(format!("{sid}.jsonl")),
        "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"do it\"}}\n",
    )
    .unwrap();
}

async fn recover(daemon: &crate::common::TestDaemon, run_id: &str) -> Value {
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/commands", daemon.url()))
        .json(&json!({ "kind": "recover_node", "node_id": "w", "iter": 1 }))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    assert!(status.is_success(), "{status}: {body}");
    body
}

/// Until `w` dies on the Runner and is interrupted.
async fn kill_the_session(daemon: &crate::common::TestDaemon, run_id: &str, clone: &Path) {
    std::fs::write(clone.join("DIE"), "").unwrap();
    let run = wait_for(
        daemon,
        run_id,
        "w interrupted",
        Duration::from_secs(25),
        |r| r["nodes"]["w"]["status"] == "interrupted",
    )
    .await;
    assert!(
        run["nodes"]["w"]["failure_reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("session_died: ")),
        "{run:#}"
    );
}

#[tokio::test]
async fn a_node_recovered_on_its_connected_runner_resumes_its_conversation_there() {
    let f = agent_fixture(DIES_THEN_COMPLETES_WHEN_RESUMED).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    // Only on the Runner's disk: the daemon's mirror gets it at the node's end.
    write_conversation(&f.daemon.repo_root().join("runner-home"), &clone, &sid);
    kill_the_session(&f.daemon, &run_id, &clone).await;

    let body = recover(&f.daemon, &run_id).await;
    assert_eq!(body["mechanism"], "reattach", "{body}");
    assert!(body.get("reason").is_none(), "no fallback: {body}");

    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to complete",
        Duration::from_secs(60),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    // The same session again: its conversation id kept, on the same Runner,
    // in the same clone (`died` was left there by the first session).
    assert_eq!(f.daemon.pinned_session_id(&run_id, "w").await, sid);
    let assigned = events(&f.daemon, &run_id)
        .await
        .into_iter()
        .filter(|e| e["kind"] == "run_assigned")
        .count();
    assert_eq!(assigned, 1, "never assigned again");
    assert_eq!(f.control.runners.requests().len(), 1);
    let output = std::fs::read_to_string(
        worktree(&f.daemon, &run_id).join(".pdo/artifacts/w/iter-1/out/output.md"),
    )
    .unwrap();
    assert_eq!(output, "resumed\n");
}

#[tokio::test]
async fn a_node_with_no_conversation_on_its_connected_runner_restarts_and_says_why() {
    let f = agent_fixture(DIES_THEN_COMPLETES_WHEN_RESUMED).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    kill_the_session(&f.daemon, &run_id, &clone).await;

    let body = recover(&f.daemon, &run_id).await;
    assert_eq!(body["mechanism"], "restart_with_artifacts", "{body}");
    assert!(
        body["reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("no conversation to resume")),
        "{body}"
    );
}
