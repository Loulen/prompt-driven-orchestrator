//! #1072 — a loop member that runs for the first time on a later lap runs that
//! lap, so its `else` back-edge re-enters the region instead of being dropped.
//!
//! `a -> b`, `b -> c` on GO, `b -> a` else; `c -> end` on Validated, `c -> a`
//! else. `b` says NO-GO on lap 1 and GO on lap 2: `c` first runs on lap 2.

use crate::common::flow::{create_run, node_is_live, wait_run, write_pipeline};
use crate::common::TestDaemon;

const PIPELINE: &str = "late-gate-loop";
const YAML: &str = r#"name: late-gate-loop
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: a, name: A, type: agent, isolated_worktree: false, inputs: [{ name: in }], outputs: [{ name: out }] }
  - { id: b, name: B, type: agent, isolated_worktree: false, inputs: [{ name: in }], outputs: [{ name: out }] }
  - { id: c, name: C, type: agent, isolated_worktree: false, inputs: [{ name: in }], outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: a, port: in }
  - source: { node: a, port: out }
    target: { node: b, port: in }
  - source: { node: b, port: out }
    target: { node: c, port: in }
    when: { Verdict: { eq: GO } }
  - source: { node: b, port: out }
    target: { node: a, port: in }
    else: true
  - source: { node: c, port: out }
    target: { node: end, port: result }
    when: { Status: { eq: Validated } }
  - source: { node: c, port: out }
    target: { node: a, port: in }
    else: true
loops:
  - { id: r, kind: bounded, members: [a, b, c], max_iter: 5 }
"#;

fn seed(repo: &std::path::Path) -> anyhow::Result<()> {
    write_pipeline(repo, PIPELINE, YAML)?;
    let prompts = repo
        .join(".pdo/pipelines")
        .join(format!("{PIPELINE}.prompts"));
    for id in ["a", "b", "c"] {
        std::fs::write(prompts.join(format!("{id}.md")), "You are a test node.\n")?;
    }
    crate::common::flow::git_init(repo)
}

/// Waits until `node_id` runs `iter`, its session up.
pub async fn wait_for_lap(daemon: &TestDaemon, run_id: &str, node_id: &str, iter: i64) {
    wait_run(
        daemon,
        run_id,
        &format!("{node_id} runs lap {iter}"),
        |run| {
            run["nodes"][node_id]["iter"].as_i64() == Some(iter)
                && run["nodes"][node_id]["status"] == "running"
        },
    )
    .await;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !node_is_live(daemon, run_id, node_id).await {
        assert!(
            std::time::Instant::now() < deadline,
            "{node_id} lap {iter} never went live"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// Completes `node_id` on `iter` with `frontmatter` in its output, as
/// `pdo complete` does.
pub async fn complete_lap(
    daemon: &TestDaemon,
    run_id: &str,
    node_id: &str,
    iter: i64,
    frontmatter: &str,
) {
    wait_for_lap(daemon, run_id, node_id, iter).await;
    let dir = crate::common::flow::worktree(daemon, run_id)
        .join(format!(".pdo/artifacts/{node_id}/iter-{iter}/out"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("output.md"),
        format!("---\n{frontmatter}\n---\nout\n"),
    )
    .unwrap();
    let (status, body) = crate::common::flow::post_json(
        daemon,
        &format!("/runs/{run_id}/nodes/{node_id}/done"),
        serde_json::json!({ "iter": iter }),
    )
    .await;
    assert_eq!(status, 200, "{node_id} completes lap {iter}: {body}");
}

#[tokio::test]
async fn a_gate_reached_first_on_lap_2_runs_lap_2_and_loops_back_on_a_rejection() {
    let daemon = TestDaemon::spawn(seed).await.unwrap();
    let run_id = create_run(&daemon, PIPELINE).await;

    complete_lap(&daemon, &run_id, "a", 1, "note: lap1").await;
    complete_lap(&daemon, &run_id, "b", 1, "Verdict: NO-GO").await;
    complete_lap(&daemon, &run_id, "a", 2, "note: lap2").await;
    complete_lap(&daemon, &run_id, "b", 2, "Verdict: GO").await;

    // The gate's first run is the region's lap 2, never lap 1.
    complete_lap(&daemon, &run_id, "c", 2, "Status: User not happy").await;

    // Its rejection re-enters the region: `a` runs lap 3, the Run never stalls.
    complete_lap(&daemon, &run_id, "a", 3, "note: lap3").await;
    complete_lap(&daemon, &run_id, "b", 3, "Verdict: GO").await;
    complete_lap(&daemon, &run_id, "c", 3, "Status: Validated").await;
    crate::common::flow::wait_run_status(&daemon, &run_id, "completed").await;
}
