//! A node whose harness binary is absent from the embedded Runner's `PATH` is
//! interrupted under `harness_binary_missing`, naming the harness: the Run
//! parks awaiting the user, as for a sandbox image or a provided Runner
//! without it (CORE-399). Before, the spawn failed with no event: the Run
//! stayed `running` with no node and no cause.
//!
//! Layer 3, through the daemon, with no tmux command override (the override
//! skips the probe): the disk-declared `ghost` harness of
//! [`crate::harness_resume_frozen_gone`] names a binary no machine has.

use crate::common::flow::{create_run, git_init, wait_node_status, write_pipeline};
use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::harness_resume_frozen_gone as ghost;

#[tokio::test]
async fn a_harness_absent_from_the_host_interrupts_its_node_naming_it() {
    let daemon = TestDaemon::spawn_with_home_override(ghost::seed, None)
        .await
        .unwrap();
    let run_id = ghost::create_run(&daemon).await;

    let run = wait_node_status(&daemon, &run_id, "cccccccc", "interrupted").await;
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

const ON_NOPE: &str = r#"name: nope
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: a, name: a, type: script, outputs: [{ name: out }] }
  - { id: b, name: b, type: agent, isolated_worktree: false, pin_harness: nope, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: a, port: task } }
  - { source: { node: a, port: out }, target: { node: b, port: task } }
  - { source: { node: b, port: out }, target: { node: end, port: result } }
"#;

/// CORE-645: a harness PDO does not know interrupts its node the same way,
/// under a code of its own: there is nothing to install.
#[tokio::test]
async fn an_unknown_harness_interrupts_its_node_naming_it() {
    ensure_pdo_on_path();
    let seed = |repo: &std::path::Path| {
        write_pipeline(repo, "nope", ON_NOPE)?;
        let prompts = repo.join(".pdo/pipelines/nope.prompts");
        std::fs::create_dir_all(&prompts)?;
        std::fs::write(
            prompts.join("a.md"),
            "#!/usr/bin/env bash\necho done > \"$PDO_OUTPUT_OUT\"\n",
        )?;
        git_init(repo)
    };
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, "nope").await;

    let run = wait_node_status(&daemon, &run_id, "b", "interrupted").await;
    assert_eq!(
        run["nodes"]["b"]["failure_reason"], "harness_unknown: node b: unknown harness 'nope'",
        "{run:#}"
    );
    assert_eq!(run["awaiting_reason_code"], "harness_unknown", "{run:#}");
    assert_eq!(run["status"], "awaiting_user", "{run:#}");
}
