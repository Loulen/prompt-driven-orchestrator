//! CORE-643: a Retry on a member of a bounded loop, from lap 2 on, resets its
//! lap and the later ones only. The laps before keep their files, and the first
//! node of the loop starts again with the review of the lap just before.
//!
//! Before the fix the Retry deleted every lap of the reviewer, and the prompt of
//! the node said the reviewer had produced nothing.
//!
//! Real daemon, real `script` nodes. Each launch of a node writes down the inputs
//! it was given (`reads/<run>/<node>-<lap>`, one line per launch), then blocks on
//! its gate (`<node>-<lap>`, or `all`). `check` says FAIL unless told otherwise.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::common::flow::{create_run, git_init, post_json, session_name, worktree};
use crate::common::{ensure_pdo_on_path, TestDaemon};

/// `gen`, then the loop `build -> check`, back to `build` on FAIL.
const REMARKS_YAML: &str = r#"name: remarks
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gen, name: gen, type: script, outputs: [{ name: out }] }
  - { id: build, name: build, type: script, outputs: [{ name: out }] }
  - { id: check, name: check, type: script, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: gen, port: task }
  - source: { node: gen, port: out }
    target: { node: build, port: spec }
  - source: { node: build, port: out }
    target: { node: check, port: code }
  - source: { node: check, port: out }
    target: { node: build, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: check, port: out }
    target: { node: end, port: result }
    when: { verdict: { eq: PASS } }
loops:
  - { id: lap, kind: bounded, members: [build, check], max_iter: 4 }
"#;

/// The loop `build -> lint -> check` with `build -> check` beside it.
const TRIANGLE_YAML: &str = r#"name: triangle
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: build, name: build, type: script, outputs: [{ name: out }] }
  - { id: lint, name: lint, type: script, outputs: [{ name: out }] }
  - { id: check, name: check, type: script, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: build, port: task }
  - source: { node: build, port: out }
    target: { node: lint, port: code }
  - source: { node: build, port: out }
    target: { node: check, port: code }
  - source: { node: lint, port: out }
    target: { node: check, port: notes }
  - source: { node: check, port: out }
    target: { node: build, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: check, port: out }
    target: { node: end, port: result }
    when: { verdict: { eq: PASS } }
loops:
  - { id: lap, kind: bounded, members: [build, lint, check], max_iter: 4 }
"#;

/// `build` calls `lint` on the laps its verdict says FAIL; `report`, after the
/// loop, reads the notes of `lint`.
const SOMETIMES_YAML: &str = r#"name: sometimes
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: build, name: build, type: script, outputs: [{ name: out }] }
  - { id: lint, name: lint, type: script, outputs: [{ name: out }] }
  - { id: check, name: check, type: script, outputs: [{ name: out }] }
  - { id: report, name: report, type: script, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: build, port: task }
  - source: { node: build, port: out }
    target: { node: check, port: code }
  - source: { node: build, port: out }
    target: { node: lint, port: code }
    when: { verdict: { eq: FAIL } }
  - source: { node: lint, port: out }
    target: { node: check, port: notes }
  - source: { node: lint, port: out }
    target: { node: report, port: notes }
  - source: { node: check, port: out }
    target: { node: build, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: check, port: out }
    target: { node: report, port: review }
    when: { verdict: { eq: PASS } }
  - source: { node: report, port: out }
    target: { node: end, port: result }
loops:
  - { id: lap, kind: bounded, members: [build, lint, check], max_iter: 4 }
"#;

/// The script of every node: write down the review and the notes given, wait for
/// the gate, then say the verdict told (FAIL by default).
fn script(dir: &Path) -> String {
    format!(
        r#"#!/usr/bin/env bash
set -euo pipefail
dir='{}'
me="$PDO_NODE_ID-$PDO_NODE_ITER"
given() {{ if [ -n "$1" ]; then tail -n 1 "$1"; else echo none; fi; }}
mkdir -p "$dir/reads/$PDO_RUN_ID"
echo "review: $(given "${{PDO_INPUT_REVIEW:-}}") | notes: $(given "${{PDO_INPUT_NOTES:-}}")" \
  >> "$dir/reads/$PDO_RUN_ID/$me"
gates="$dir/gates/$PDO_RUN_ID"
while [ ! -f "$gates/$me" ] && [ ! -f "$gates/all" ]; do sleep 0.1; done
verdict=FAIL
if [ -f "$dir/verdicts/$PDO_RUN_ID/$me" ]; then verdict=$(cat "$dir/verdicts/$PDO_RUN_ID/$me"); fi
printf -- '---\nverdict: %s\n---\n%s %s\n' "$verdict" "$me" "$verdict" > "$PDO_OUTPUT_OUT"
"#,
        dir.display()
    )
}

fn seed(repo: &Path, dir: &Path) -> anyhow::Result<()> {
    let pipelines = repo.join(".pdo").join("pipelines");
    for (name, yaml, nodes) in [
        ("remarks", REMARKS_YAML, vec!["gen", "build", "check"]),
        ("triangle", TRIANGLE_YAML, vec!["build", "lint", "check"]),
        (
            "sometimes",
            SOMETIMES_YAML,
            vec!["build", "lint", "check", "report"],
        ),
    ] {
        let prompts = pipelines.join(format!("{name}.prompts"));
        std::fs::create_dir_all(&prompts)?;
        std::fs::write(pipelines.join(format!("{name}.yaml")), yaml)?;
        for node in nodes {
            std::fs::write(prompts.join(format!("{node}.md")), script(dir))?;
        }
    }
    git_init(repo)
}

/// What a launch that was given `review` (and no notes) wrote down.
fn read(review: &str) -> String {
    format!("review: {review} | notes: none")
}

/// One Run of one of the pipelines above.
struct Bench {
    daemon: TestDaemon,
    dir: tempfile::TempDir,
    id: String,
}

impl Bench {
    async fn new(pipeline: &str) -> Self {
        ensure_pdo_on_path();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let daemon = TestDaemon::spawn(move |repo| seed(repo, &path))
            .await
            .unwrap();
        let id = create_run(&daemon, pipeline).await;
        Bench { daemon, dir, id }
    }

    /// The loop of `remarks` at work on `node`, lap `lap`, every lap before done.
    async fn at(node: &str, lap: i64) -> Self {
        let b = Self::new("remarks").await;
        b.open("gen-1");
        for done in 1..lap {
            b.open(&format!("build-{done}"));
            b.open(&format!("check-{done}"));
        }
        if node == "check" {
            b.open(&format!("build-{lap}"));
        }
        b.launched(node, lap, 1).await;
        b
    }

    fn put(&self, folder: &str, name: &str, text: &str) {
        let d = self.dir.path().join(folder).join(&self.id);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(name), text).unwrap();
    }

    /// Open the gate `name` (`build-2`, or `all`).
    fn open(&self, name: &str) {
        self.put("gates", name, "");
    }

    /// The lap `name` (`check-2`) says `verdict` instead of FAIL.
    fn says(&self, name: &str, verdict: &str) {
        self.put("verdicts", name, verdict);
    }

    /// What each launch of `node` on `lap` was given, oldest first.
    fn reads(&self, node: &str, lap: i64) -> Vec<String> {
        let file = self.dir.path().join("reads").join(&self.id);
        std::fs::read_to_string(file.join(format!("{node}-{lap}")))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    /// Wait until `node` was launched `times` times on `lap` and is at work there.
    /// Answers what its last launch was given.
    async fn launched(&self, node: &str, lap: i64, times: usize) -> String {
        self.wait(&format!("{node}#{lap} launched {times} times"), |run| {
            let state = &run["nodes"][node];
            self.reads(node, lap).len() == times
                && state["status"] == "running"
                && state["iter"] == lap
        })
        .await;
        self.reads(node, lap).pop().unwrap()
    }

    /// Poll the Run until `check` accepts it (60 s: several laps of real sessions
    /// on a shared machine).
    async fn wait<F: Fn(&serde_json::Value) -> bool>(
        &self,
        what: &str,
        check: F,
    ) -> serde_json::Value {
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        loop {
            let run = self.daemon.get_json(&format!("/runs/{}", self.id)).await;
            if check(&run) {
                return run;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the Run never reached: {what}; last state: {run}"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// [`Self::wait`], the sweep of the dead sessions run at each poll.
    async fn wait_ticking<F: Fn(&serde_json::Value) -> bool>(
        &self,
        what: &str,
        check: F,
    ) -> serde_json::Value {
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        loop {
            self.daemon.run_stale_detection_tick().await;
            let run = self.daemon.get_json(&format!("/runs/{}", self.id)).await;
            if check(&run) {
                return run;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the Run never reached: {what}; last state: {run}"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// After a Retry of `build` on lap 2, its gate open: it is given the review of
    /// lap 1, and `check` starts again on lap 2, never on lap 1.
    async fn reads_lap_1_again_then_checks_lap_2(&self) {
        self.launched("check", 2, 2).await;
        assert_eq!(self.reads("build", 2)[1], read("check-1 FAIL"));
        assert_eq!(self.laps("node_started", "check").await, [1, 2, 2]);
    }

    async fn completed(&self) -> serde_json::Value {
        self.wait("completed", |r| r["status"] == "completed").await
    }

    async fn post(&self, node: &str, gesture: &str) -> serde_json::Value {
        let url = format!("/runs/{}/nodes/{node}/{gesture}", self.id);
        let (status, body) = post_json(&self.daemon, &url, serde_json::json!({})).await;
        assert_eq!(status, 200, "{gesture} {node}: {body}");
        body
    }

    async fn retry(&self, node: &str) -> serde_json::Value {
        self.post(node, "retry").await
    }

    /// The laps of every `kind` of `node`, in the order of the log.
    async fn laps(&self, kind: &str, node: &str) -> Vec<i64> {
        self.log()
            .await
            .iter()
            .filter(|e| e["kind"] == kind && e["node_id"] == node)
            .map(|e| e["iter"].as_i64().unwrap())
            .collect()
    }

    async fn log(&self) -> Vec<serde_json::Value> {
        let events = format!("/runs/{}/events", self.id);
        self.daemon
            .get_json(&events)
            .await
            .as_array()
            .unwrap()
            .clone()
    }

    fn lap_dir(&self, node: &str, lap: i64) -> PathBuf {
        worktree(&self.daemon, &self.id)
            .join(".pdo/artifacts")
            .join(node)
            .join(format!("iter-{lap}"))
    }

    /// Every file of each `(node, lap)`, with its bytes.
    fn files(&self, laps: &[(&str, i64)]) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        for (node, lap) in laps {
            let root = self.lap_dir(node, *lap);
            assert!(root.exists(), "{} exists", root.display());
            collect(&root, &mut files);
        }
        files
    }
}

fn collect(dir: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, files);
        } else {
            files.insert(path.clone(), std::fs::read(&path).unwrap());
        }
    }
}

#[tokio::test]
async fn a_retry_on_lap_2_reads_the_review_of_lap_1() {
    let b = Bench::at("build", 2).await;
    b.says("check-2", "PASS");
    let before = b.files(&[("build", 1), ("check", 1)]);

    let answer = b.retry("build").await;

    assert_eq!(answer["iter"], 2, "{answer}");
    assert_eq!(answer["invalidated"], serde_json::json!(["check", "end"]));
    assert_eq!(b.launched("build", 2, 2).await, read("check-1 FAIL"));
    b.open("all");
    b.completed().await;
    assert_eq!(b.files(&[("build", 1), ("check", 1)]), before);
    assert_eq!(b.laps("node_started", "check").await, [1, 2]);
}

#[tokio::test]
async fn a_retry_on_lap_3_reads_the_review_of_lap_2_only() {
    let b = Bench::at("build", 3).await;
    let earlier = [("build", 1), ("build", 2), ("check", 1), ("check", 2)];
    let before = b.files(&earlier);

    b.retry("build").await;

    assert_eq!(b.launched("build", 3, 2).await, read("check-2 FAIL"));
    assert_eq!(b.files(&earlier), before);
}

#[tokio::test]
async fn a_retry_while_the_reviewer_works_resets_its_lap_only() {
    let b = Bench::at("check", 2).await;
    let before = b.files(&[("check", 1)]);
    let at_work = b.lap_dir("check", 2);
    std::fs::create_dir_all(&at_work).unwrap();
    std::fs::write(at_work.join("draft.md"), "half a review").unwrap();

    b.retry("build").await;

    assert_eq!(b.laps("node_stopped", "check").await, [2]);
    assert!(!at_work.join("draft.md").exists(), "lap 2 starts afresh");
    b.reads_lap_1_again_then_checks_lap_2().await;
    assert_eq!(b.files(&[("check", 1)]), before);
}

#[tokio::test]
async fn a_retry_after_a_pass_reads_the_last_fail_never_the_pass() {
    let b = Bench::new("remarks").await;
    b.says("check-2", "PASS");
    b.open("all");
    b.completed().await;

    b.retry("build").await;

    b.wait("build#2 launched again", |_| b.reads("build", 2).len() == 2)
        .await;
    assert_eq!(b.reads("build", 2)[1], read("check-1 FAIL"));
    b.completed().await;
    assert_eq!(b.laps("node_started", "check").await, [1, 2, 2]);
}

#[tokio::test]
async fn a_retry_after_the_reviewer_was_stopped_reads_the_lap_before() {
    let b = Bench::at("check", 2).await;
    b.post("check", "stop").await;

    b.retry("build").await;

    b.reads_lap_1_again_then_checks_lap_2().await;
}

/// The session of `check` died: the Run waits for its user, and the re-open the
/// Retry embeds drops `check` before the Retry resets it.
#[tokio::test]
async fn a_retry_after_the_reviewer_died_reads_the_lap_before() {
    let b = Bench::at("check", 2).await;
    let session = session_name(&b.id, "check", 2);
    let killed = std::process::Command::new("tmux")
        .args(["-L", &b.daemon.tmux_socket(), "kill-session", "-t"])
        .arg(format!("={session}"))
        .status()
        .unwrap();
    assert!(killed.success(), "kill-session {session}");
    let parked = b.wait_ticking("parked", |r| r["status"] == "awaiting_user");
    assert_eq!(parked.await["nodes"]["check"]["status"], "interrupted");

    b.retry("build").await;

    b.reads_lap_1_again_then_checks_lap_2().await;
}

#[tokio::test]
async fn two_retries_in_a_row_read_the_same_review() {
    let b = Bench::at("build", 2).await;

    b.retry("build").await;
    assert_eq!(b.launched("build", 2, 2).await, read("check-1 FAIL"));
    b.retry("build").await;
    assert_eq!(b.launched("build", 2, 3).await, read("check-1 FAIL"));

    b.open("build-2");
    b.open("check-2");
    assert_eq!(b.launched("build", 3, 1).await, read("check-2 FAIL"));
}

/// The relance de boucle: its new pass reads no review of the pass before, and a
/// Retry inside that pass does not bring one back.
#[tokio::test]
async fn a_retry_before_the_loop_reads_no_earlier_review() {
    let b = Bench::at("build", 2).await;
    b.retry("build").await;
    b.launched("build", 2, 2).await;
    let before = b.files(&[("build", 1), ("check", 1)]);

    b.retry("gen").await;
    b.open("gen-2");
    assert_eq!(b.launched("build", 3, 1).await, read("none"));
    b.retry("build").await;
    assert_eq!(b.launched("build", 3, 2).await, read("none"));

    assert_eq!(b.files(&[("build", 1), ("check", 1)]), before);
    b.open("build-3");
    b.open("check-3");
    assert_eq!(b.launched("build", 4, 1).await, read("check-3 FAIL"));
}

/// The laps kept are read, never taken for a lap done: `check` waits for the
/// `lint` of its own lap.
#[tokio::test]
async fn a_member_waits_for_the_lap_of_its_other_producer() {
    let b = Bench::new("triangle").await;
    for gate in ["build-1", "lint-1", "check-1"] {
        b.open(gate);
    }
    b.launched("build", 2, 1).await;
    b.retry("build").await;
    b.launched("build", 2, 2).await;

    b.open("build-2");
    b.launched("lint", 2, 1).await;
    assert_eq!(b.laps("node_started", "check").await, [1]);
    b.open("lint-2");

    let given = b.launched("check", 2, 1).await;
    assert_eq!(given, "review: none | notes: lint-2 FAIL");
}

/// `lint` runs on lap 1 only. What comes after the loop reads its notes, as it
/// does without a Retry.
#[tokio::test]
async fn a_member_the_retried_lap_skips_is_still_read_after_the_loop() {
    let b = Bench::new("sometimes").await;
    for gate in ["build-1", "lint-1", "check-1"] {
        b.open(gate);
    }
    b.says("build-2", "PASS");
    b.says("check-2", "PASS");
    b.launched("build", 2, 1).await;

    b.retry("build").await;
    b.launched("build", 2, 2).await;
    b.open("all");
    b.completed().await;

    assert_eq!(b.laps("node_started", "lint").await, [1]);
    assert_eq!(b.reads("check", 2), ["review: none | notes: none"]);
    assert_eq!(
        b.reads("report", 1),
        ["review: check-2 PASS | notes: lint-1 FAIL"]
    );
}

/// `check` is reset and waits for `build`: a Retry on it runs the loop's lap.
#[tokio::test]
async fn a_retry_on_a_member_already_reset_keeps_the_laps_before() {
    let b = Bench::at("build", 2).await;
    let before = b.files(&[("check", 1)]);
    b.retry("build").await;
    b.launched("build", 2, 2).await;

    let answer = b.retry("check").await;

    assert_eq!(answer["iter"], 2, "{answer}");
    assert_eq!(b.files(&[("check", 1)]), before);
}
