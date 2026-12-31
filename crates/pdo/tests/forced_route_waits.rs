//! A route forced while another branch works waits for that branch, `End`
//! included, and the target reads its result; a lap that started goes to its end,
//! though the cap of the loop is lowered under it.
//!
//! Real daemon, real `script` nodes, which the test holds with files.

use std::path::Path;

use serde_json::{json, Value};

use crate::common::flow::{
    create_run, git_init, post_json, wait_node_status, wait_run_status, worktree, write_pipeline,
};
use crate::common::{ensure_pdo_on_path, TestDaemon};

/// `review` refuses while `docs` works; both lead to TARGET.
const BESIDE: &str = r#"name: beside
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: review, name: review, type: script, outputs: [{ name: out }] }
  - { id: docs, name: docs, type: script, outputs: [{ name: out }] }
  - { id: ship, name: ship, type: script, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: review, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: docs, port: task } }
  - { source: { node: review, port: out }, target: { node: TARGET, port: result }, when: { verdict: { eq: PASS } } }
  - { source: { node: docs, port: out }, target: { node: TARGET, port: DOCS } }
  - { source: { node: ship, port: out }, target: { node: end, port: result } }
"#;

const LOOP: &str = r#"name: laps
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: docs, name: build, type: script, outputs: [{ name: out }] }
  - { id: review, name: review, type: script, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: docs, port: task } }
  - { source: { node: docs, port: out }, target: { node: review, port: code } }
  - { source: { node: review, port: out }, target: { node: docs, port: review }, when: { verdict: { eq: FAIL } } }
  - { source: { node: review, port: out }, target: { node: end, port: result }, when: { verdict: { eq: PASS } } }
loops:
  - { id: lp, kind: bounded, members: [docs, review], max_iter: 3 }
"#;

fn seed(repo: &Path, dir: &Path) -> anyhow::Result<()> {
    let head = format!(
        "#!/usr/bin/env bash\nset -euo pipefail\nd='{}'\n",
        dir.display()
    );
    let held = |node: &str, says: &str| {
        format!(
            "{head}while [ -f \"$d/hold-{node}\" ]; do sleep 0.1; done\n\
             printf -- '{says}' > \"$PDO_OUTPUT_OUT\"\n"
        )
    };
    let to_ship = BESIDE.replace("TARGET", "ship").replace("DOCS", "docs");
    // Without `ship`: fed by nothing, it would be a root, at work and leading to `End`.
    let to_end: String = BESIDE
        .replace("TARGET", "end")
        .replace("DOCS", "result")
        .split_inclusive('\n')
        .filter(|line| !line.contains("ship"))
        .collect();
    for (name, yaml) in [("ship", &*to_ship), ("end", &*to_end), ("laps", LOOP)] {
        write_pipeline(repo, name, yaml)?;
        let prompts = repo.join(format!(".pdo/pipelines/{name}.prompts"));
        let refusal = held("review", "---\\nverdict: FAIL\\n---\\n");
        std::fs::write(prompts.join("review.md"), refusal)?;
        std::fs::write(prompts.join("docs.md"), held("docs", "the docs\\n"))?;
        let copies = format!("{head}cat \"$PDO_INPUT_DOCS\" > \"$PDO_OUTPUT_OUT\"\n");
        std::fs::write(prompts.join("ship.md"), copies)?;
    }
    git_init(repo)
}

struct Bench {
    daemon: TestDaemon,
    dir: tempfile::TempDir,
    run_id: String,
}

impl Bench {
    /// Start a Run of `pipeline`, `node` held.
    async fn start(pipeline: &str, node: &str) -> Self {
        ensure_pdo_on_path();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let daemon = TestDaemon::spawn(move |repo| seed(repo, &path))
            .await
            .unwrap();
        let mut bench = Self {
            daemon,
            dir,
            run_id: String::new(),
        };
        bench.hold(node);
        bench.run_id = create_run(&bench.daemon, pipeline).await;
        bench
    }

    fn hold(&self, node: &str) {
        std::fs::write(self.dir.path().join(format!("hold-{node}")), "").unwrap();
    }

    fn release(&self, node: &str) {
        std::fs::remove_file(self.dir.path().join(format!("hold-{node}"))).unwrap();
    }

    async fn command(&self, command: Value) -> Value {
        let path = format!("/runs/{}/commands", self.run_id);
        let (status, answer) = post_json(&self.daemon, &path, command).await;
        assert_eq!(status, 200, "{answer}");
        answer
    }

    /// `review` said FAIL, and its route is forced to `target` while `docs` works.
    async fn forced_to(target: &str) -> Self {
        let bench = Self::start(target, "docs").await;
        wait_node_status(&bench.daemon, &bench.run_id, "review", "completed").await;
        wait_node_status(&bench.daemon, &bench.run_id, "docs", "running").await;
        let route = json!({ "kind": "force_route", "from": "review", "target": target });
        let answer = bench.command(route).await;
        assert_eq!(answer["waits_for"], json!(["docs"]), "{answer}");
        let run = bench.run().await;
        assert_eq!(run["status"], "running", "{run:#}");
        assert_eq!(run["nodes"]["docs"]["status"], "running", "{run:#}");
        assert_eq!(bench.laps_of("ship").await, 0);
        bench
    }

    async fn run(&self) -> Value {
        let path = format!("/runs/{}", self.run_id);
        self.daemon.get_json(&path).await
    }

    /// How many times `node` started.
    async fn laps_of(&self, node: &str) -> usize {
        let path = format!("/runs/{}/events", self.run_id);
        let events = self.daemon.get_json(&path).await;
        let of = |e: &&Value| e["kind"] == "node_started" && e["node_id"] == node;
        events.as_array().unwrap().iter().filter(of).count()
    }
}

#[tokio::test]
async fn the_target_of_a_forced_route_starts_after_the_branch_at_work_and_reads_it() {
    let bench = Bench::forced_to("ship").await;

    bench.release("docs");

    wait_run_status(&bench.daemon, &bench.run_id, "completed").await;
    let shipped =
        worktree(&bench.daemon, &bench.run_id).join(".pdo/artifacts/ship/iter-1/out/output.md");
    assert_eq!(std::fs::read_to_string(shipped).unwrap(), "the docs\n");
    assert_eq!(bench.laps_of("ship").await, 1);
}

#[tokio::test]
async fn a_route_forced_to_end_lets_the_branch_at_work_finish() {
    let bench = Bench::forced_to("end").await;

    bench.release("docs");

    let run = wait_run_status(&bench.daemon, &bench.run_id, "completed").await;
    assert_eq!(run["nodes"]["docs"]["status"], "completed", "{run:#}");
}

#[tokio::test]
async fn a_lap_in_progress_goes_to_its_end_under_a_lowered_cap() {
    let bench = Bench::start("laps", "review").await;
    wait_node_status(&bench.daemon, &bench.run_id, "review", "running").await;
    bench.hold("docs");
    bench.release("review");
    let second = |run: &Value| run["nodes"]["docs"]["iter"] == 2;
    let (daemon, run_id) = (&bench.daemon, &bench.run_id);
    crate::common::flow::wait_run(daemon, run_id, "lap 2 is open", second).await;

    let lowered = json!({ "kind": "set_region_max_iter", "region_id": "lp", "max_iter": 1 });
    bench.command(lowered).await;
    bench.release("docs");

    let run = wait_run_status(daemon, run_id, "awaiting_user").await;
    assert_eq!(run["awaiting_reason_code"], "region_exhausted", "{run:#}");
    assert_eq!(run["nodes"]["review"]["iter"], 2, "{run:#}");
    let laps = (bench.laps_of("docs").await, bench.laps_of("review").await);
    assert_eq!(laps, (2, 2), "{run:#}");
}
