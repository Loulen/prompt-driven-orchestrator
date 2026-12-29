//! CORE-684: a loop node whose launch fails at lap 2 or later, before
//! `node_started`, stays at that lap, and every gesture starts it.
//!
//! `node_interrupted` opens no iteration row (the session never started), and
//! the post-fold reconciliation used to reset the node's `iter` to its last row:
//! lap 1, completed. Restart was then refused, Reopen did nothing and Retry
//! played lap 1 again, behind the loop's counter: the Run stayed `running` for
//! good, or completed without lap 2.
//!
//! Real daemon, real `script` nodes. The launch of lap 2 is made to fail by the
//! daemon's own one-shot seam (`arm_spawn_panic`), armed while `judge` holds
//! lap 1 on its gate file. Recover is played in `pdo-run`'s lifecycle tests, on
//! agent nodes.

use std::path::Path;

use serde_json::{json, Value};

use crate::common::flow::{
    create_run, git_init, post_json, wait_node_status, wait_run, wait_run_status,
};
use crate::common::{ensure_pdo_on_path, TestDaemon};

const PIPELINE: &str = "loop-launch";

/// `work` and `judge` turn a bounded loop of three laps at most.
const LOOP_YAML: &str = r#"name: loop-launch
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: work, name: work, type: script, outputs: [{ name: code }] }
  - { id: judge, name: judge, type: script, outputs: [{ name: review }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: work, port: task }
  - source: { node: work, port: code }
    target: { node: judge, port: code }
  - source: { node: judge, port: review }
    target: { node: work, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: judge, port: review }
    target: { node: end, port: result }
    when: { verdict: { eq: PASS } }
loops:
  - { id: work_loop, kind: bounded, members: [work, judge], max_iter: 3 }
"#;

const WORK: &str = "#!/usr/bin/env bash\nset -euo pipefail\n\
    printf 'lap %s\\n' \"$PDO_NODE_ITER\" > \"$PDO_OUTPUT_CODE\"\n";

/// `judge` waits for its gate on lap 1, then says PASS from lap `pass_at` on.
fn judge(gate: &Path, pass_at: i64) -> String {
    format!(
        "#!/usr/bin/env bash\nset -euo pipefail\n\
         if [ \"$PDO_NODE_ITER\" = 1 ]; then\n\
           while [ ! -f '{gate}' ]; do sleep 0.1; done\n\
         fi\n\
         if [ \"$PDO_NODE_ITER\" -ge {pass_at} ]; then v=PASS; else v=FAIL; fi\n\
         printf -- '---\\nverdict: %s\\n---\\nreview\\n' \"$v\" > \"$PDO_OUTPUT_REVIEW\"\n",
        gate = gate.display()
    )
}

fn seed(repo: &Path, gate: &Path, pass_at: i64) -> anyhow::Result<()> {
    let pipelines = repo.join(".pdo").join("pipelines");
    let prompts = pipelines.join(format!("{PIPELINE}.prompts"));
    std::fs::create_dir_all(&prompts)?;
    std::fs::write(pipelines.join(format!("{PIPELINE}.yaml")), LOOP_YAML)?;
    std::fs::write(prompts.join("work.md"), WORK)?;
    std::fs::write(prompts.join("judge.md"), judge(gate, pass_at))?;
    git_init(repo)
}

/// A Run parked by the failed launch of `work` at lap 2, and the lap it shows.
struct Parked {
    daemon: TestDaemon,
    run_id: String,
    shown: i64,
    _gates: tempfile::TempDir,
}

impl Parked {
    async fn new(pass_at: i64) -> Self {
        ensure_pdo_on_path();
        let gates = tempfile::tempdir().unwrap();
        let gate = gates.path().join("judge");
        let seeded = gate.clone();
        let daemon = TestDaemon::spawn(move |repo| seed(repo, &seeded, pass_at))
            .await
            .unwrap();
        let run_id = create_run(&daemon, PIPELINE).await;
        wait_node_status(&daemon, &run_id, "judge", "running").await;

        // The next launch is `work` at lap 2: it fails before `node_started`.
        daemon.arm_spawn_panic();
        std::fs::write(&gate, "").unwrap();
        let run = wait_run_status(&daemon, &run_id, "awaiting_user").await;
        let work = &run["nodes"]["work"];
        assert_eq!(work["status"], "interrupted", "{run}");
        let shown = work["iter"].as_i64().unwrap();
        let parked = Self {
            daemon,
            run_id,
            shown,
            _gates: gates,
        };
        assert_eq!(parked.starts().await, ["work#1", "judge#1"]);
        parked
    }

    /// Every `node_started` of the log, in order, as `node#lap`.
    async fn starts(&self) -> Vec<String> {
        let path = format!("/runs/{}/events", self.run_id);
        let events = self.daemon.get_json(&path).await;
        let events = events.as_array().unwrap().iter();
        events
            .filter(|e| e["kind"] == "node_started")
            .map(|e| format!("{}#{}", e["node_id"].as_str().unwrap(), e["iter"]))
            .collect()
    }

    async fn accepted(&self, path: &str, body: Value) {
        let path = format!("/runs/{}/{path}", self.run_id);
        let (status, answer) = post_json(&self.daemon, &path, body).await;
        assert_eq!(status, 200, "{path}: {answer}");
    }

    /// The Run ends `completed`, having started `starts` and nothing else.
    async fn completes_with(&self, starts: &[&str]) {
        let run = wait_run(&self.daemon, &self.run_id, "the Run ends", |run| {
            ["completed", "failed", "halted", "awaiting_user"]
                .contains(&run["status"].as_str().unwrap_or(""))
        })
        .await;
        assert_eq!(run["status"], "completed", "{run}");
        assert_eq!(self.starts().await, starts);
    }
}

const TWO_LAPS: [&str; 4] = ["work#1", "judge#1", "work#2", "judge#2"];

#[tokio::test]
async fn restart_starts_the_lap_whose_launch_failed() {
    let parked = Parked::new(2).await;
    assert_eq!(parked.shown, 2, "the lap whose launch failed is shown");
    let restart = json!({ "kind": "restart_node", "node_id": "work", "iter": parked.shown });
    parked.accepted("commands", restart).await;
    parked.completes_with(&TWO_LAPS).await;
}

#[tokio::test]
async fn retry_starts_the_lap_whose_launch_failed() {
    let parked = Parked::new(2).await;
    parked.accepted("nodes/work/retry", json!({})).await;
    parked.completes_with(&TWO_LAPS).await;
}

#[tokio::test]
async fn reopen_starts_the_lap_whose_launch_failed() {
    let parked = Parked::new(2).await;
    let reopen = json!({ "kind": "reopen_run" });
    parked.accepted("commands", reopen).await;
    parked.completes_with(&TWO_LAPS).await;
}

#[tokio::test]
async fn start_starts_the_lap_whose_launch_failed_not_the_next_one() {
    let parked = Parked::new(2).await;
    parked.accepted("nodes/work/start", json!({})).await;
    parked.completes_with(&TWO_LAPS).await;
}

/// The loop goes on past the lap started again: `judge` says FAIL at lap 2 too.
#[tokio::test]
async fn the_loop_goes_on_after_a_retry_of_the_failed_launch() {
    let parked = Parked::new(3).await;
    parked.accepted("nodes/work/retry", json!({})).await;
    let three_laps = [&TWO_LAPS[..], &["work#3", "judge#3"]].concat();
    parked.completes_with(&three_laps).await;
}
