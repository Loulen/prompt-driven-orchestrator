//! A node whose harness binary is absent from the embedded Runner's `PATH` is
//! interrupted under `harness_binary_missing`, naming the harness: the Run
//! parks awaiting the user, as for a sandbox image or a provided Runner
//! without it (CORE-399). Before, the spawn failed with no event: the Run
//! stayed `running` with no node and no cause.
//!
//! Layer 3, through the daemon, with no tmux command override (the override
//! skips the probe): the disk-declared `ghost` harness of
//! [`crate::harness_resume_frozen_gone`] names a binary no machine has.

use std::time::{Duration, Instant};

use crate::common::TestDaemon;
use crate::harness_resume_frozen_gone::{create_run, seed};

#[tokio::test]
async fn a_harness_absent_from_the_host_interrupts_its_node_naming_it() {
    let daemon = TestDaemon::spawn_with_home_override(seed, None)
        .await
        .unwrap();
    let run_id = create_run(&daemon).await;

    let deadline = Instant::now() + Duration::from_secs(20);
    let run = loop {
        let run: serde_json::Value = reqwest::get(format!("{}/runs/{run_id}", daemon.url()))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if run["nodes"]["cccccccc"]["status"] == "interrupted" {
            break run;
        }
        assert!(Instant::now() < deadline, "never interrupted: {run:#}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let reason = run["nodes"]["cccccccc"]["failure_reason"]
        .as_str()
        .unwrap_or_default();
    assert!(
        reason.starts_with("harness_binary_missing: ")
            && reason.contains("harness `ghost` not found on Runner embedded"),
        "{run:#}"
    );
    assert_eq!(
        run["awaiting_reason_code"], "harness_binary_missing",
        "{run:#}"
    );
    assert_eq!(run["status"], "awaiting_user", "{run:#}");
}
