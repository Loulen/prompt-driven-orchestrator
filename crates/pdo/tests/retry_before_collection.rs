//! CORE-722: a Retry on a node placed before a collection plays the whole new
//! list, items 1 to N, then what follows. The results of the items before are
//! cleared, and an item still at work is stopped and never counts.
//!
//! Before the fix, the Retry took the items out of the Run but not the fact that
//! the collection had been played: no item started again, and the Run ended
//! `completed` without the work, or stayed `running` until it read as stalled.
//!
//! Real daemon, real `script` nodes. `gen` reads its list from a file the test
//! writes between two tries, and numbers its plan with its own iteration, so
//! every result says which try of `gen` it comes from.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::flow::{
    create_run, git_init, post_json, wait_run, wait_run_status, worktree, write_pipeline,
};
use crate::common::{ensure_pdo_on_path, TestDaemon};

/// `gen -> work, once per topic -> sum -> end`. `guard` completes the edge that
/// enters the collection; `beside` is one more edge.
fn yaml(name: &str, isolated: bool, guard: &str, beside: &str) -> String {
    format!(
        r#"name: {name}
version: "1.0"
nodes:
  - {{ id: start, name: Start, type: start, outputs: [{{ name: user_prompt }}] }}
  - {{ id: gen, name: gen, type: script, outputs: [{{ name: plan }}] }}
  - {{ id: work, name: work, type: script, isolated_worktree: {isolated}, outputs: [{{ name: out }}] }}
  - {{ id: sum, name: sum, type: script, outputs: [{{ name: total }}] }}
  - {{ id: end, name: End, type: end, inputs: [{{ name: result }}] }}
edges:
  - {{ source: {{ node: start, port: user_prompt }}, target: {{ node: gen, port: task }} }}
  - {{ source: {{ node: gen, port: plan }}, target: {{ node: work, port: plan }}{guard} }}
  - {{ source: {{ node: work, port: out }}, target: {{ node: sum, port: parts }} }}
  - {{ source: {{ node: sum, port: total }}, target: {{ node: end, port: result }} }}
{beside}loops:
  - {{ id: fan, kind: collection, over: topics, members: [work] }}
"#
    )
}

const WHEN_GO: &str = ", when: { route: { eq: go } }";
const GEN_TO_SUM: &str =
    "  - { source: { node: gen, port: plan }, target: { node: sum, port: plan } }\n";
const ELSE_TO_SUM: &str =
    "  - { source: { node: gen, port: plan }, target: { node: sum, port: plan }, else: true }\n";

fn seed(repo: &Path, dir: &Path) -> anyhow::Result<()> {
    let head = format!(
        "#!/usr/bin/env bash\nset -euo pipefail\nd='{}'\n\
         hold() {{ while [ -f \"$d/hold-$1\" ]; do sleep 0.1; done; }}\n",
        dir.display()
    );
    let gen = format!(
        "{head}hold \"gen-$PDO_NODE_ITER\"\n\
         printf -- '---\\nroute: %s\\ntopics: [%s]\\n---\\nplan %s\\n' \
         \"$(cat \"$d/route\")\" \"$(cat \"$d/topics\")\" \"$PDO_NODE_ITER\" > \"$PDO_OUTPUT_PLAN\"\n"
    );
    // A hold names the plan and the item: a later try is never held by it.
    let work = format!(
        "{head}plan=$(tail -n 1 \"$PDO_INPUT_PLAN\")\nk=\"${{plan#plan }}-$PDO_NODE_ITER\"\n\
         echo $$ > \"$d/pid-$k\"\nhold \"$k\"\n\
         printf '%s of %s\\n' \"${{PDO_ITEM:-no item}}\" \"$plan\" | tee \"item-$PDO_NODE_ITER.txt\" \
         > \"$PDO_OUTPUT_OUT\"\n"
    );
    let sum = format!(
        "{head}: > \"$PDO_OUTPUT_TOTAL\"\n\
         while read -r part; do\n  if [ -n \"$part\" ]; then cat \"$part\" >> \"$PDO_OUTPUT_TOTAL\"; fi\n\
         done <<< \"${{PDO_INPUT_PARTS:-}}\"\n"
    );
    for (name, yaml) in [
        ("shared", yaml("shared", false, "", "")),
        ("isolated", yaml("isolated", true, "", "")),
        ("guarded", yaml("guarded", false, WHEN_GO, GEN_TO_SUM)),
        ("either", yaml("either", false, WHEN_GO, ELSE_TO_SUM)),
    ] {
        write_pipeline(repo, name, &yaml)?;
        let prompts = repo.join(format!(".pdo/pipelines/{name}.prompts"));
        for (node, script) in [("gen", &gen), ("work", &work), ("sum", &sum)] {
            std::fs::write(prompts.join(format!("{node}.md")), script)?;
        }
    }
    git_init(repo)
}

/// One Run of one of the pipelines above, on its own daemon.
struct Bench {
    daemon: TestDaemon,
    dir: tempfile::TempDir,
    run_id: String,
}

impl Bench {
    /// Start a Run whose `gen` takes `route` and lists `topics`, the `held`
    /// scripts waiting (`gen-<iteration>`, or `<plan>-<item>`).
    async fn start(pipeline: &str, route: &str, topics: &str, held: &[&str]) -> Self {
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
        bench.gives(route, topics);
        for name in held {
            bench.hold(name);
        }
        bench.run_id = create_run(&bench.daemon, pipeline).await;
        bench
    }

    /// A Run over, its `topics` played.
    async fn over(pipeline: &str, topics: &str) -> Self {
        let bench = Self::start(pipeline, "go", topics, &[]).await;
        bench.completes_with(1, topics).await;
        bench
    }

    /// What the next try of `gen` writes.
    fn gives(&self, route: &str, topics: &str) {
        std::fs::write(self.dir.path().join("route"), route).unwrap();
        std::fs::write(self.dir.path().join("topics"), topics).unwrap();
    }

    fn hold(&self, name: &str) {
        std::fs::write(self.dir.path().join(format!("hold-{name}")), "").unwrap();
    }

    fn release(&self, name: &str) {
        std::fs::remove_file(self.dir.path().join(format!("hold-{name}"))).unwrap();
    }

    async fn events(&self) -> Vec<Value> {
        let path = format!("/runs/{}/events", self.run_id);
        let events = self.daemon.get_json(&path).await;
        events.as_array().unwrap().clone()
    }

    /// Retry `gen`; returns the length of the log before it.
    async fn retry_gen(&self) -> usize {
        let before = self.events().await.len();
        let path = format!("/runs/{}/nodes/gen/retry", self.run_id);
        let (status, answer) = post_json(&self.daemon, &path, json!({})).await;
        assert_eq!(status, 200, "Retry gen: {answer}");
        before
    }

    /// How many `kind` events the log has from `from` on, of `node` if any.
    async fn count(&self, from: usize, kind: &str, node: Option<&str>) -> usize {
        let events = self.events().await;
        let of_kind = |e: &&Value| e["kind"] == kind && node.is_none_or(|n| e["node_id"] == n);
        events[from..].iter().filter(of_kind).count()
    }

    fn artifacts(&self) -> PathBuf {
        worktree(&self.daemon, &self.run_id).join(".pdo/artifacts")
    }

    /// The Run ends, `work` having played each of `topics` as listed by the
    /// `plan`th try of `gen` and nothing else, and `sum` having read just that.
    async fn completes_with(&self, plan: i64, topics: &str) {
        let run = wait_run_status(&self.daemon, &self.run_id, "completed").await;
        let topics: Vec<&str> = topics.split(", ").filter(|t| !t.is_empty()).collect();
        let total: String = topics
            .iter()
            .map(|topic| format!("{topic} of plan {plan}\n"))
            .collect();
        assert_eq!(self.total(), total, "{run:#}");
        let laps = run["nodes"]["work"]["iterations"].as_array();
        let done: Vec<(i64, &str)> = laps
            .into_iter()
            .flatten()
            .map(|l| (l["iter"].as_i64().unwrap(), l["status"].as_str().unwrap()))
            .collect();
        let listed: Vec<(i64, &str)> = (1..=topics.len() as i64)
            .map(|item| (item, "completed"))
            .collect();
        assert_eq!(done, listed, "{run:#}");
        let after_the_last = format!("work/iter-{}", topics.len() + 1);
        assert!(!self.artifacts().join(after_the_last).exists());
    }

    fn total(&self) -> String {
        let path = self.artifacts().join("sum/iter-1/total/output.md");
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// The process of `item`, as played for the `plan`th try of `gen`.
    async fn pid(&self, plan: i64, item: i64) -> String {
        let file = self.dir.path().join(format!("pid-{plan}-{item}"));
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        loop {
            match std::fs::read_to_string(&file) {
                Ok(pid) if pid.ends_with('\n') => return pid.trim().to_string(),
                _ => {}
            }
            assert!(
                std::time::Instant::now() < deadline,
                "item {item} of plan {plan} never started"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Wait until the process `pid` is gone.
    async fn is_gone(&self, pid: &str) {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while std::process::Command::new("kill")
            .args(["-0", pid])
            .output()
            .unwrap()
            .status
            .success()
        {
            assert!(std::time::Instant::now() < deadline, "{pid} still runs");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// The Run ends without its collection: `work` skipped, `sum` run once.
    async fn completes_without_the_collection(&self, from: usize) {
        let run = wait_run_status(&self.daemon, &self.run_id, "completed").await;
        assert_eq!(run["nodes"]["work"]["status"], "skipped", "{run:#}");
        assert_eq!(run["nodes"]["sum"]["status"], "completed", "{run:#}");
        assert_eq!(self.total(), "");
        assert_eq!(self.count(from, "node_started", Some("work")).await, 0);
        assert_eq!(self.count(from, "node_started", Some("sum")).await, 1);
    }
}

#[tokio::test]
async fn a_finished_run_plays_the_whole_new_list() {
    let run = Bench::over("shared", "alpha, beta").await;

    for (plan, topics, items) in [(2, "alpha, beta, gamma", 3), (3, "delta, beta", 2)] {
        run.gives("go", topics);
        let before = run.retry_gen().await;
        run.completes_with(plan, topics).await;
        assert_eq!(run.count(before, "collection_started", None).await, 1);
        assert_eq!(run.count(before, "node_started", Some("work")).await, items);
        assert_eq!(run.count(before, "node_started", Some("sum")).await, 1);
    }
}

#[tokio::test]
async fn an_item_at_work_is_stopped_and_every_item_starts_again() {
    let run = Bench::start("shared", "go", "alpha, beta", &["1-2"]).await;
    let old = run.pid(1, 2).await;
    wait_run(&run.daemon, &run.run_id, "item 1 is done", |r| {
        let laps = r["nodes"]["work"]["iterations"].as_array();
        let mut laps = laps.into_iter().flatten();
        laps.any(|lap| lap["iter"] == 1 && lap["status"] == "completed")
    })
    .await;

    let before = run.retry_gen().await;
    run.is_gone(&old).await;
    run.completes_with(2, "alpha, beta").await;
    assert_eq!(
        run.count(before, "node_completed", Some("work")).await,
        2,
        "nothing of the old try counts"
    );
}

/// An empty list ends right by accident without the fix: its own event tells.
#[tokio::test]
async fn an_empty_list_then_a_list_are_both_played() {
    let run = Bench::over("shared", "alpha, beta").await;

    run.gives("go", "");
    let before = run.retry_gen().await;
    run.completes_with(2, "").await;
    assert_eq!(run.count(before, "collection_empty", None).await, 1);
    assert_eq!(run.count(before, "node_started", Some("work")).await, 0);
    assert_eq!(run.count(before, "node_started", Some("sum")).await, 1);

    run.gives("go", "alpha, beta");
    let before = run.retry_gen().await;
    run.completes_with(3, "alpha, beta").await;
    assert_eq!(run.count(before, "collection_started", None).await, 1);
}

#[tokio::test]
async fn two_retries_in_a_row_play_the_list_once() {
    let run = Bench::over("shared", "alpha, beta").await;
    run.hold("gen-2");
    let before = run.retry_gen().await;
    run.retry_gen().await;
    run.completes_with(3, "alpha, beta").await;
    assert_eq!(run.count(before, "collection_started", None).await, 1);
    assert_eq!(run.count(before, "node_started", Some("work")).await, 2);
    run.release("gen-2");
}

/// The branch to the collection is not taken: what follows does not wait for it,
/// whether the collection was played before or never.
#[tokio::test]
async fn a_collection_no_longer_taken_does_not_hold_what_follows() {
    for pipeline in ["guarded", "either"] {
        let run = Bench::over(pipeline, "alpha, beta").await;
        run.gives("around", "alpha, beta");
        let before = run.retry_gen().await;
        run.completes_without_the_collection(before).await;
    }
}

#[tokio::test]
async fn a_collection_never_taken_does_not_hold_what_follows() {
    for pipeline in ["guarded", "either"] {
        let run = Bench::start(pipeline, "around", "alpha, beta", &[]).await;
        run.completes_without_the_collection(0).await;
    }
}

#[tokio::test]
async fn isolated_items_all_start_again_and_deliver() {
    let run = Bench::over("isolated", "alpha, beta").await;
    run.gives("go", "alpha, beta, gamma");
    run.retry_gen().await;
    run.completes_with(2, "alpha, beta, gamma").await;
    for (item, topic) in [(1, "alpha"), (2, "beta"), (3, "gamma")] {
        let file = worktree(&run.daemon, &run.run_id).join(format!("item-{item}.txt"));
        assert_eq!(
            std::fs::read_to_string(file).unwrap(),
            format!("{topic} of plan 2\n")
        );
    }
}
