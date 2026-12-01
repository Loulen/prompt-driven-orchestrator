//! A harness blocked on a dialog at start (CORE-400): the node's terminal
//! shows the dialog of the managed settings, the node turns « Awaiting you »
//! within seconds with the cause `harness_dialog` and the banner's words; the
//! answer takes the dialog off the screen, the node resumes and completes. On
//! the embedded Runner and on a Runner an extension provides; a node without
//! a dialog is not affected.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::provided_runner::{agent_fixture, create_run, events, seed, wait_for, AGENT_YAML};

/// Within seconds: under the liveness sweep's 30 s.
const WITHIN_SECONDS: Duration = Duration::from_secs(15);

/// An agent that shows the dialog, waits for `answer` to exist (the person's
/// answer), scrolls the dialog off its screen, then completes.
fn dialog_agent(answer: &Path) -> String {
    format!(
        "printf 'Managed settings\\nOnly accept if you trust your organization'\"'\"'s IT administration.\\n\
         \\n 1. Yes, I trust these settings\\n 2. No, exit Claude Code\\n'; \
         while [ ! -f {answer} ]; do sleep 0.2; done; \
         for i in $(seq 1 30); do echo \"working $i\"; done; sleep 6; \
         mkdir -p .pdo/artifacts/w/iter-1/out; echo done > .pdo/artifacts/w/iter-1/out/output.md; \
         pdo complete; exec sleep 600",
        answer = answer.display()
    )
}

async fn awaits_on_the_dialog_then_resumes_once_answered(daemon: &TestDaemon, answer: &Path) {
    let run_id = create_run(daemon).await;
    let run = wait_for(daemon, &run_id, "w awaiting", WITHIN_SECONDS, |r| {
        r["nodes"]["w"]["status"] == "awaiting_user"
    })
    .await;
    assert_eq!(run["status"], "awaiting_user", "{run:#}");
    let awaiting = &run["nodes"]["w"]["awaiting"];
    assert_eq!(awaiting["cause"], "harness_dialog", "{run:#}");
    assert_eq!(
        awaiting["message"],
        "Trust your organization's managed settings? Answer 1 (yes) or 2 (exit) in the terminal"
    );
    assert_eq!(awaiting["dialog"]["title"], "Claude Code is asking you");
    assert_eq!(run["awaiting_reason_code"], Value::Null, "not an incident");
    assert_eq!(
        run["awaiting_reason"],
        "w: Claude Code asks to trust your organization's managed settings · answer in the node's terminal"
    );

    std::fs::write(answer, "1").unwrap();
    let run = wait_for(daemon, &run_id, "w resumed", WITHIN_SECONDS, |r| {
        r["nodes"]["w"]["status"] != "awaiting_user"
    })
    .await;
    assert_eq!(run["nodes"]["w"]["status"], "running", "{run:#}");
    assert_eq!(run["nodes"]["w"]["awaiting"], Value::Null, "{run:#}");
    let run = wait_for(
        daemon,
        &run_id,
        "the Run to complete",
        Duration::from_secs(60),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    let events = events(daemon, &run_id).await;
    let of = |kind: &str| {
        events
            .iter()
            .filter(|e| e["kind"] == kind && e["node_id"] == "w")
            .collect::<Vec<_>>()
    };
    assert_eq!(of("node_awaiting_user").len(), 1, "declared once");
    let resumed = of("node_resumed");
    assert_eq!(resumed.len(), 1, "{events:#?}");
    assert_eq!(resumed[0]["payload"]["source"], "harness_dialog_answered");
}

#[tokio::test]
async fn a_node_blocked_on_its_harness_dialog_awaits_you_then_resumes_on_the_embedded_runner() {
    let answers = tempfile::tempdir().unwrap();
    let answer = answers.path().join("answer");
    ensure_pdo_on_path();
    let daemon = TestDaemon::spawn_with_override(
        seed(AGENT_YAML, vec![("w", "do it".to_string())]),
        Some(dialog_agent(&answer)),
    )
    .await
    .unwrap();
    awaits_on_the_dialog_then_resumes_once_answered(&daemon, &answer).await;
}

#[tokio::test]
async fn a_node_blocked_on_its_harness_dialog_awaits_you_then_resumes_on_a_provided_runner() {
    let answers = tempfile::tempdir().unwrap();
    let answer = answers.path().join("answer");
    let f = agent_fixture(&dialog_agent(&answer)).await;
    awaits_on_the_dialog_then_resumes_once_answered(&f.daemon, &answer).await;
}

#[tokio::test]
async fn a_node_without_a_dialog_never_awaits() {
    ensure_pdo_on_path();
    let daemon = TestDaemon::spawn_with_override(
        seed(AGENT_YAML, vec![("w", "do it".to_string())]),
        Some(
            "echo 'working'; sleep 5; mkdir -p .pdo/artifacts/w/iter-1/out; \
             echo done > .pdo/artifacts/w/iter-1/out/output.md; pdo complete; exec sleep 600"
                .to_string(),
        ),
    )
    .await
    .unwrap();
    let run_id = create_run(&daemon).await;
    let run = wait_for(
        &daemon,
        &run_id,
        "the Run to complete",
        Duration::from_secs(60),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert!(
        !events(&daemon, &run_id)
            .await
            .iter()
            .any(|e| e["kind"] == "node_awaiting_user"),
        "no wait declared"
    );
}
