//! The death of a node's session on a Runner an extension provides
//! (CORE-399): told by the Runner (`SessionEnded`), it interrupts the node
//! within seconds with the session's exit code and its last lines; a harness
//! absent from the Runner refuses the launch naming the harness and the
//! Runner; a session that ends after its `pdo complete` is no death, one
//! that ends after a refused completion is. Every cause names the Runner as
//! its provider does (CORE-405).

use std::time::Duration;

use crate::provided_runner::{agent_fixture, agent_fixture_with, create_run, events, wait_for};
use crate::test_extension::runners::RUNNER_NAME;

/// How long a death may take to show: under the liveness sweep's 30 s.
const UNDER_THE_SWEEP: Duration = Duration::from_secs(25);

fn reason_of(run: &serde_json::Value) -> String {
    run["nodes"]["w"]["failure_reason"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

#[tokio::test]
async fn an_agent_exiting_on_the_runner_interrupts_its_node_with_its_exit_code_and_last_lines() {
    let f = agent_fixture("echo 'first line'; echo 'Error: the harness gave up'; exit 3").await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(&f.daemon, &run_id, "w interrupted", UNDER_THE_SWEEP, |r| {
        r["nodes"]["w"]["status"] == "interrupted"
    })
    .await;
    let reason = reason_of(&run);
    assert!(reason.starts_with("session_died: "), "{run:#}");
    assert!(reason.contains("exit code 3"), "{reason}");
    assert!(
        reason.contains(&format!("on Runner {RUNNER_NAME}")),
        "{reason}"
    );
    assert!(
        reason.contains("first line\nError: the harness gave up"),
        "{reason}"
    );
    assert_eq!(run["awaiting_reason_code"], "session_died", "{run:#}");
    // Applied once: the Runner's resends and the sweep add no second one.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let interrupted = events(&f.daemon, &run_id)
        .await
        .into_iter()
        .filter(|e| e["kind"] == "node_interrupted" && e["node_id"] == "w")
        .count();
    assert_eq!(interrupted, 1);
}

#[tokio::test]
async fn a_harness_absent_from_the_runner_refuses_the_launch_naming_both() {
    let f = agent_fixture_with(|setup| {
        // No tail replaced: the Runner launches the real harness, which its
        // PATH lacks.
        setup.env.push((
            "PDO_HARNESS_PROBE_PATH".into(),
            "/nonexistent-harness-dir".into(),
        ));
    })
    .await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(&f.daemon, &run_id, "w interrupted", UNDER_THE_SWEEP, |r| {
        r["nodes"]["w"]["status"] == "interrupted"
    })
    .await;
    let reason = reason_of(&run);
    assert!(
        reason.contains(&format!(
            "harness `claude` not found on Runner {RUNNER_NAME}"
        )),
        "{run:#}"
    );
    assert_eq!(
        run["awaiting_reason_code"], "harness_binary_missing",
        "{run:#}"
    );
}

#[tokio::test]
async fn a_session_ending_after_its_pdo_complete_is_no_death() {
    let f = agent_fixture(
        "mkdir -p .pdo/artifacts/w/iter-1/out; echo done > .pdo/artifacts/w/iter-1/out/output.md; \
         pdo complete; exit 0",
    )
    .await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to end",
        Duration::from_secs(60),
        |r| r["status"] == "completed" || r["nodes"]["w"]["status"] == "interrupted",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(
        !events(&f.daemon, &run_id)
            .await
            .iter()
            .any(|e| e["kind"] == "node_interrupted"),
        "no death after the completion"
    );
}

#[tokio::test]
async fn an_agent_exiting_after_a_refused_completion_is_still_told_dead() {
    // No output written: the completion is refused, the agent then exits.
    let f = agent_fixture("pdo complete; echo \"refused=$?\"; exit 4").await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(&f.daemon, &run_id, "w interrupted", UNDER_THE_SWEEP, |r| {
        r["nodes"]["w"]["status"] == "interrupted"
    })
    .await;
    let reason = reason_of(&run);
    assert!(reason.contains("exit code 4"), "{run:#}");
    assert!(reason.contains("refused=3"), "{reason}");
}
