//! CORE-681: a Retry on a node placed before a bounded loop that went past lap 1
//! (the relance de boucle). The loop goes on at lap `N + 1`, the new pass may
//! have as many laps as the pass under way (a cap changed by hand counts), the
//! files of the laps already played stay on disk, and a lap still at work at the
//! Retry is stopped and never counts.
//!
//! Before the fix, the loop's counter stayed at `N` while its members started
//! again on lap 1: the first FAIL of the new pass was dropped as an old lap and
//! the Run stayed `running` for good.
//!
//! Real daemon, real `script` nodes. `check` blocks on a gate file keyed by Run
//! **and** lap (a surviving old process never takes a later lap's gate) and
//! reads its verdict per lap (FAIL by default). `gen` blocks from its second
//! run on, so a test can Retry it again while it runs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::common::flow::{create_run, git_init, post_json, session_name, tmux_session_exists};
use crate::common::{ensure_pdo_on_path, TestDaemon};

const YAML: &str = r#"name: relap
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gen, name: gen, type: script, outputs: [{ name: spec }] }
  - { id: build, name: build, type: script, outputs: [{ name: code }] }
  - { id: check, name: check, type: script, outputs: [{ name: review }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: gen, port: task }
  - source: { node: gen, port: spec }
    target: { node: build, port: spec }
  - source: { node: build, port: code }
    target: { node: check, port: code }
  - source: { node: check, port: review }
    target: { node: build, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: check, port: review }
    target: { node: end, port: result }
    when: { verdict: { eq: PASS } }
loops:
  - { id: build_loop, kind: bounded, members: [build, check], max_iter: 3 }
"#;

/// The same loop, with `lint`, a member `build` calls on a FAIL only, whose notes
/// `report` reads once the loop is over.
const SOMETIMES_YAML: &str = r#"name: sometimes
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: gen, name: gen, type: script, outputs: [{ name: spec }] }
  - { id: build, name: build, type: script, outputs: [{ name: code }] }
  - { id: lint, name: lint, type: script, outputs: [{ name: notes }] }
  - { id: check, name: check, type: script, outputs: [{ name: review }] }
  - { id: report, name: report, type: script, outputs: [{ name: text }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: gen, port: task }
  - source: { node: gen, port: spec }
    target: { node: build, port: spec }
  - source: { node: build, port: code }
    target: { node: check, port: code }
  - source: { node: build, port: code }
    target: { node: lint, port: code }
    when: { verdict: { eq: FAIL } }
  - source: { node: lint, port: notes }
    target: { node: check, port: notes }
  - source: { node: lint, port: notes }
    target: { node: report, port: notes }
  - source: { node: check, port: review }
    target: { node: build, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: check, port: review }
    target: { node: report, port: review }
    when: { verdict: { eq: PASS } }
  - source: { node: report, port: text }
    target: { node: end, port: result }
loops:
  - { id: build_loop, kind: bounded, members: [build, lint, check], max_iter: 3 }
"#;

/// Block until `<gates>/<run>/<name>` or `<gates>/<run>/all` exists.
fn wait_gate(gates: &Path, name: &str) -> String {
    format!(
        "d='{}'/\"$PDO_RUN_ID\"\nwhile [ ! -f \"$d/{name}\" ] && [ ! -f \"$d/all\" ]; do sleep 0.1; done",
        gates.display()
    )
}

fn seed(repo: &Path, dir: &Path) -> anyhow::Result<()> {
    let gates = dir.join("gates");
    let verdicts = dir.join("verdicts");
    let head = "#!/usr/bin/env bash\nset -euo pipefail\n";
    let gen = format!(
        "{head}if [ \"$PDO_NODE_ITER\" -ge 2 ]; then\n{}\nfi\n\
         printf 'spec %s\\n' \"$PDO_NODE_ITER\" > \"$PDO_OUTPUT_SPEC\"\n",
        wait_gate(&gates, "gen-$PDO_NODE_ITER")
    );
    let build = format!("{head}printf 'code %s\\n' \"$PDO_NODE_ITER\" > \"$PDO_OUTPUT_CODE\"\n");
    let check = format!(
        "{head}{}\nv=FAIL\nf='{}'/\"$PDO_RUN_ID/$PDO_NODE_ITER\"\n\
         if [ -f \"$f\" ]; then v=$(cat \"$f\"); fi\n\
         printf -- '---\\nverdict: %s\\n---\\nreview lap %s\\n' \"$v\" \"$PDO_NODE_ITER\" \
         > \"$PDO_OUTPUT_REVIEW\"\n",
        wait_gate(&gates, "$PDO_NODE_ITER"),
        verdicts.display()
    );
    // `build` of `sometimes` calls `lint` at lap 1 only.
    let picky = format!(
        "{head}v=PASS\nif [ \"$PDO_NODE_ITER\" = 1 ]; then v=FAIL; fi\n\
         printf -- '---\\nverdict: %s\\n---\\n' \"$v\" > \"$PDO_OUTPUT_CODE\"\n"
    );
    let lint =
        format!("{head}printf 'notes of lap %s\\n' \"$PDO_NODE_ITER\" > \"$PDO_OUTPUT_NOTES\"\n");
    let report = format!(
        "{head}notes=none\nif [ -n \"${{PDO_INPUT_NOTES:-}}\" ]; then notes=$(cat \"$PDO_INPUT_NOTES\"); fi\n\
         printf 'read: %s\\n' \"$notes\" > \"$PDO_OUTPUT_TEXT\"\n"
    );
    let pipelines = repo.join(".pdo").join("pipelines");
    let relap = vec![("gen", &gen), ("build", &build), ("check", &check)];
    let sometimes = vec![
        ("gen", &gen),
        ("build", &picky),
        ("lint", &lint),
        ("check", &check),
        ("report", &report),
    ];
    for (name, yaml, scripts) in [
        ("relap", YAML, relap),
        ("sometimes", SOMETIMES_YAML, sometimes),
    ] {
        let prompts = pipelines.join(format!("{name}.prompts"));
        std::fs::create_dir_all(&prompts)?;
        std::fs::write(pipelines.join(format!("{name}.yaml")), yaml)?;
        for (node, body) in scripts {
            std::fs::write(prompts.join(format!("{node}.md")), body)?;
        }
    }
    git_init(repo)
}

struct Bench {
    daemon: TestDaemon,
    dir: tempfile::TempDir,
}

impl Bench {
    async fn new() -> Self {
        ensure_pdo_on_path();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let daemon = TestDaemon::spawn(move |repo| seed(repo, &path))
            .await
            .unwrap();
        Bench { daemon, dir }
    }

    /// Open the gate `name` (`1`, `gen-2`, `all`…) of `run`.
    fn open(&self, run: &str, name: &str) {
        let d = self.dir.path().join("gates").join(run);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(name), "").unwrap();
    }

    /// `check` says `verdict` at `lap` of `run`.
    fn verdict(&self, run: &str, lap: i64, verdict: &str) {
        let d = self.dir.path().join("verdicts").join(run);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(lap.to_string()), verdict).unwrap();
    }

    async fn run(&self, id: &str) -> serde_json::Value {
        self.daemon.get_json(&format!("/runs/{id}")).await
    }

    async fn events(&self, id: &str) -> Vec<serde_json::Value> {
        self.daemon
            .get_json(&format!("/runs/{id}/events"))
            .await
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    /// Poll the Run until `check` accepts it (90 s: several laps of real
    /// sessions on a shared machine).
    async fn wait<F: Fn(&serde_json::Value) -> bool>(
        &self,
        id: &str,
        what: &str,
        check: F,
    ) -> serde_json::Value {
        let deadline = std::time::Instant::now() + Duration::from_secs(90);
        loop {
            let run = self.run(id).await;
            if check(&run) {
                return run;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "run {id} never reached: {what}; last state: {run}"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// `check` is running lap `lap`.
    async fn check_running(&self, id: &str, lap: i64) {
        self.wait(id, &format!("check#{lap} running"), |r| {
            r["nodes"]["check"]["status"] == "running" && r["nodes"]["check"]["iter"] == lap
        })
        .await;
    }

    /// The Run rests (`completed` or parked) with its loop at `lap`.
    async fn rests_at(&self, id: &str, status: &str, lap: i64) -> serde_json::Value {
        self.wait(id, &format!("{status} at lap {lap}"), |r| {
            r["status"] == status && r["loop_states"]["build_loop"]["current_iter"] == lap
        })
        .await
    }

    async fn retry_gen(&self, id: &str) {
        let (status, body) = post_json(
            &self.daemon,
            &format!("/runs/{id}/nodes/gen/retry"),
            serde_json::json!({}),
        )
        .await;
        assert_eq!(status, 200, "Retry gen: {body}");
    }

    /// `pdo run region <run> build_loop --max <cap>`.
    async fn set_max(&self, id: &str, cap: i64) {
        let (status, body) = post_json(
            &self.daemon,
            &format!("/runs/{id}/commands"),
            serde_json::json!({
                "kind": "set_region_max_iter", "region_id": "build_loop", "max_iter": cap,
            }),
        )
        .await;
        assert_eq!(status, 200, "--max {cap}: {body}");
    }

    /// « Edit for this run », saved: `edit` changes the YAML, `prompts` the scripts.
    async fn save(
        &self,
        id: &str,
        edit: impl Fn(&str) -> String,
        prompts: serde_json::Value,
    ) -> (u16, serde_json::Value) {
        let url = format!("{}/runs/{id}/pipeline", self.daemon.url());
        let client = reqwest::Client::new();
        let now: serde_json::Value = client.get(&url).send().await.unwrap().json().await.unwrap();
        let yaml = edit(now["yaml"].as_str().unwrap());
        let resp = client
            .put(&url)
            .json(&serde_json::json!({ "yaml": yaml, "prompts": prompts }))
            .send()
            .await
            .unwrap();
        let status = resp.status().as_u16();
        (status, resp.json().await.unwrap_or_default())
    }

    /// The cap the Run applies to its loop, as the loop's corner and panel read it.
    async fn cap(&self, id: &str) -> i64 {
        self.run(id).await["region_max_iter_overrides"]["build_loop"]
            .as_i64()
            .unwrap_or(3)
    }

    fn artifacts(&self, id: &str) -> PathBuf {
        crate::common::flow::worktree(&self.daemon, id)
            .join(".pdo")
            .join("artifacts")
    }

    /// Every file under `<node>/iter-<lap>` for each `(node, lap)`, with its bytes.
    fn files(&self, id: &str, laps: &[(&str, i64)]) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        for (node, lap) in laps {
            let root = self.artifacts(id).join(node).join(format!("iter-{lap}"));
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

fn position(log: &[serde_json::Value], kind: &str, node: &str, iter: i64) -> Option<usize> {
    log.iter()
        .position(|e| e["kind"] == kind && e["node_id"] == node && e["iter"] == iter)
}

fn started(log: &[serde_json::Value], node: &str, iter: i64) -> bool {
    position(log, "node_started", node, iter).is_some()
}

/// The `(iter, max_iter, relap_from)` of every `loop_iter_started`.
fn laps(log: &[serde_json::Value]) -> Vec<(i64, i64, Option<i64>)> {
    log.iter()
        .filter(|e| e["kind"] == "loop_iter_started")
        .map(|e| {
            let p = &e["payload"];
            (
                p["iter"].as_i64().unwrap(),
                p["max_iter"].as_i64().unwrap(),
                p["relap_from"].as_i64(),
            )
        })
        .collect()
}

fn loop_at(run: &serde_json::Value) -> (i64, i64) {
    let ls = &run["loop_states"]["build_loop"];
    (
        ls["current_iter"].as_i64().unwrap(),
        ls["max_iter"].as_i64().unwrap(),
    )
}

#[tokio::test]
async fn a_retry_during_lap_2_goes_on_at_lap_3() {
    let b = Bench::new().await;
    let id = create_run(&b.daemon, "relap").await;
    b.open(&id, "1");
    b.check_running(&id, 2).await;
    let before = b.files(&id, &[("build", 1), ("build", 2), ("check", 1)]);

    b.retry_gen(&id).await;

    let log = b.events(&id).await;
    let stopped = position(&log, "node_stopped", "check", 2).expect("check#2 stopped");
    let reset = log
        .iter()
        .position(|e| e["kind"] == "node_invalidated" && e["node_id"] == "check")
        .expect("check reset");
    assert!(stopped < reset, "stop #{stopped} before reset #{reset}");
    assert_eq!(loop_at(&b.run(&id).await), (3, 5));
    assert!(!tmux_session_exists(
        &b.daemon,
        &session_name(&id, "check", 2)
    ));

    b.open(&id, "all");
    let run = b.rests_at(&id, "awaiting_user", 5).await;
    assert_eq!(run["awaiting_reason_code"], "region_exhausted", "{run}");
    assert_eq!(loop_at(&run), (5, 5));
    let log = b.events(&id).await;
    for lap in 3..=5 {
        assert!(started(&log, "build", lap), "build#{lap}: {log:#?}");
        assert!(started(&log, "check", lap), "check#{lap}: {log:#?}");
    }
    assert!(!started(&log, "build", 6));
    assert_eq!(
        b.files(&id, &[("build", 1), ("build", 2), ("check", 1)]),
        before
    );
}

/// The cap counts from the lap of the last Retry: 6, not 5 + 3.
#[tokio::test]
async fn a_second_retry_during_lap_3_goes_on_up_to_lap_6() {
    let b = Bench::new().await;
    let id = create_run(&b.daemon, "relap").await;
    b.open(&id, "1");
    b.check_running(&id, 2).await;
    b.retry_gen(&id).await;
    assert_eq!(loop_at(&b.run(&id).await), (3, 5));
    b.open(&id, "gen-2");
    b.check_running(&id, 3).await;

    b.retry_gen(&id).await;
    assert_eq!(loop_at(&b.run(&id).await), (4, 6));

    b.open(&id, "all");
    let run = b.rests_at(&id, "awaiting_user", 6).await;
    assert_eq!(run["awaiting_reason_code"], "region_exhausted", "{run}");
    assert_eq!(loop_at(&run), (6, 6));
    let log = b.events(&id).await;
    assert!(started(&log, "check", 6));
    assert!(!started(&log, "build", 7));
}

/// The new pass may have as many laps as the pass under way, whoever set its cap.
#[tokio::test]
async fn a_maximum_changed_by_hand_counts_after_a_retry() {
    let b = Bench::new().await;
    let id = create_run(&b.daemon, "relap").await;
    b.open(&id, "1");
    b.check_running(&id, 2).await;
    b.set_max(&id, 4).await;
    b.retry_gen(&id).await;
    assert_eq!(loop_at(&b.run(&id).await), (3, 6), "2 + 4");

    b.open(&id, "gen-2");
    b.check_running(&id, 3).await;
    b.set_max(&id, 9).await;
    b.retry_gen(&id).await;
    assert_eq!(loop_at(&b.run(&id).await), (4, 10), "3 + (9 - 2)");

    // Lowered to the laps played before the pass: one lap all the same.
    b.open(&id, "gen-3");
    b.check_running(&id, 4).await;
    b.set_max(&id, 3).await;
    b.retry_gen(&id).await;
    assert_eq!(loop_at(&b.run(&id).await), (5, 5), "one lap at least");

    b.open(&id, "all");
    let run = b.rests_at(&id, "awaiting_user", 5).await;
    assert_eq!(run["awaiting_reason_code"], "region_exhausted", "{run}");
    let log = b.events(&id).await;
    assert!(started(&log, "check", 5) && !started(&log, "build", 6));
}

/// « Edit for this run » on a loop a Retry took past its declared number of laps.
#[tokio::test]
async fn the_pipeline_of_the_run_is_edited_after_a_retry() {
    let b = Bench::new().await;
    let id = create_run(&b.daemon, "relap").await;
    let laps = |from: i64, to: i64| {
        move |yaml: &str| {
            let from = format!("max_iter: {from}");
            assert!(yaml.contains(&from), "{from} in {yaml}");
            yaml.replace(&from, &format!("max_iter: {to}"))
        }
    };
    let same = |yaml: &str| yaml.to_string();
    let none = serde_json::json!({});
    b.open(&id, "1");
    b.check_running(&id, 2).await;
    b.retry_gen(&id).await;
    b.open(&id, "gen-2");
    b.open(&id, "3");
    b.check_running(&id, 4).await;

    // Lap 4 of a loop of 3: a script is changed, and the cap stays the Retry's.
    let script = "#!/usr/bin/env bash\nprintf 'edited, lap %s\\n' \"$PDO_NODE_ITER\" > \"$PDO_OUTPUT_CODE\"\n";
    let saved = b
        .save(&id, same, serde_json::json!({ "build": script }))
        .await;
    assert_eq!(saved.0, 200, "{}", saved.1);
    assert_eq!(b.cap(&id).await, 5);

    // The number of laps is changed: it counts for the pass under way.
    let saved = b.save(&id, laps(3, 4), none.clone()).await;
    assert_eq!(saved.0, 200, "{}", saved.1);
    assert_eq!(b.cap(&id).await, 6, "2 + 4");
    let refused = b.save(&id, laps(4, 1), none.clone()).await;
    assert_eq!(refused.0, 409, "lap 3 would be the last: {}", refused.1);
    assert_eq!(b.cap(&id).await, 6);

    // `--max`, then a save that leaves the number alone, then one that changes it.
    b.set_max(&id, 9).await;
    assert_eq!(b.save(&id, same, none.clone()).await.0, 200);
    assert_eq!(b.cap(&id).await, 9);
    assert_eq!(b.save(&id, laps(4, 3), none).await.0, 200);
    assert_eq!(b.cap(&id).await, 5, "2 + 3");

    b.open(&id, "all");
    let run = b.rests_at(&id, "awaiting_user", 5).await;
    assert_eq!(run["awaiting_reason_code"], "region_exhausted", "{run}");
    let built = |lap: i64| {
        let file = b
            .artifacts(&id)
            .join(format!("build/iter-{lap}/code/output.md"));
        std::fs::read_to_string(file).unwrap()
    };
    assert_eq!(built(4), "code 4\n");
    assert_eq!(built(5), "edited, lap 5\n");
}

/// A member that ran in lap 1 and that the whole new pass skips keeps its file,
/// and what comes after the loop does not read it.
#[tokio::test]
async fn a_member_the_new_pass_skips_keeps_its_earlier_file() {
    let b = Bench::new().await;
    let id = create_run(&b.daemon, "sometimes").await;
    b.verdict(&id, 2, "PASS");
    b.verdict(&id, 3, "PASS");
    b.open(&id, "all");
    b.rests_at(&id, "completed", 2).await;
    let laps = [("lint", 1), ("build", 1), ("build", 2), ("check", 2)];
    let before = b.files(&id, &laps);
    let report = b.artifacts(&id).join("report/iter-1/text/output.md");
    let read = || std::fs::read_to_string(&report).unwrap();
    assert_eq!(read(), "read: notes of lap 1\n");

    b.retry_gen(&id).await;
    let run = b.rests_at(&id, "completed", 3).await;

    assert_eq!(run["nodes"]["lint"]["status"], "skipped", "{run}");
    assert_eq!(b.files(&id, &laps), before);
    assert_eq!(read(), "read: none\n", "lap 1's notes are not this pass's");
}

#[tokio::test]
async fn a_retry_after_the_loop_ran_out_goes_on_at_lap_4() {
    let b = Bench::new().await;
    let id = create_run(&b.daemon, "relap").await;
    b.open(&id, "all");
    b.rests_at(&id, "awaiting_user", 3).await;

    b.retry_gen(&id).await;
    assert_eq!(loop_at(&b.run(&id).await), (4, 6));

    let run = b.rests_at(&id, "awaiting_user", 6).await;
    assert_eq!(run["awaiting_reason_code"], "region_exhausted", "{run}");
    assert_eq!(loop_at(&run), (6, 6));
    let log = b.events(&id).await;
    assert!(started(&log, "build", 5) && started(&log, "check", 6));
    assert!(!started(&log, "build", 7));
}

#[tokio::test]
async fn a_retry_after_a_pass_reopens_the_loop_at_lap_3() {
    let b = Bench::new().await;
    let id = create_run(&b.daemon, "relap").await;
    b.verdict(&id, 2, "PASS");
    b.verdict(&id, 4, "PASS");
    b.open(&id, "all");
    b.rests_at(&id, "completed", 2).await;

    b.retry_gen(&id).await;
    assert_eq!(loop_at(&b.run(&id).await), (3, 5));

    b.rests_at(&id, "completed", 4).await;
    let log = b.events(&id).await;
    assert!(started(&log, "build", 4), "{log:#?}");
    assert!(!started(&log, "build", 5));
}

#[tokio::test]
async fn a_retry_after_a_pass_then_pass_completes() {
    let b = Bench::new().await;
    let id = create_run(&b.daemon, "relap").await;
    b.verdict(&id, 2, "PASS");
    b.verdict(&id, 3, "PASS");
    b.open(&id, "all");
    b.rests_at(&id, "completed", 2).await;

    b.retry_gen(&id).await;

    let run = b.rests_at(&id, "completed", 3).await;
    assert_eq!(loop_at(&run), (3, 5));
    assert!(!started(&b.events(&id).await, "build", 4));
}

#[tokio::test]
async fn a_retry_keeps_the_files_of_earlier_laps() {
    let b = Bench::new().await;
    let id = create_run(&b.daemon, "relap").await;
    b.verdict(&id, 2, "PASS");
    b.verdict(&id, 4, "PASS");
    b.open(&id, "all");
    b.rests_at(&id, "completed", 2).await;
    let earlier = [("build", 1), ("build", 2), ("check", 1), ("check", 2)];
    let before = b.files(&id, &earlier);
    assert!(b.artifacts(&id).join("gen").join("iter-1").exists());

    b.retry_gen(&id).await;
    b.rests_at(&id, "completed", 4).await;

    assert_eq!(b.files(&id, &earlier), before, "laps 1 and 2 untouched");
    let lap_one = b.artifacts(&id).join("check").join("iter-1");
    assert!(
        before.iter().any(|(p, bytes)| p.starts_with(&lap_one)
            && String::from_utf8_lossy(bytes).contains("review lap 1")),
        "lap 1's review is still there"
    );
    // `gen` is not a loop member: reset as before, its old run gone.
    assert!(!b.artifacts(&id).join("gen").join("iter-1").exists());
    assert!(b.artifacts(&id).join("gen").join("iter-2").exists());
}

#[tokio::test]
async fn two_retries_in_a_row_open_one_lap() {
    let b = Bench::new().await;
    let id = create_run(&b.daemon, "relap").await;
    b.open(&id, "1");
    b.check_running(&id, 2).await;

    b.retry_gen(&id).await;
    b.wait(&id, "gen#2 running", |r| {
        r["nodes"]["gen"]["status"] == "running" && r["nodes"]["gen"]["iter"] == 2
    })
    .await;
    b.retry_gen(&id).await;
    assert_eq!(loop_at(&b.run(&id).await), (3, 5), "no lap burnt");
    let relaps: Vec<_> = laps(&b.events(&id).await)
        .into_iter()
        .filter(|(_, _, from)| from.is_some())
        .collect();
    assert_eq!(relaps, vec![(3, 5, Some(2))]);

    // Lap 3 reached: a third Retry opens lap 4 of 6.
    b.open(&id, "gen-3");
    b.check_running(&id, 3).await;
    b.retry_gen(&id).await;
    assert_eq!(loop_at(&b.run(&id).await), (4, 6));

    b.open(&id, "all");
    b.rests_at(&id, "awaiting_user", 6).await;
    let log = b.events(&id).await;
    assert!(started(&log, "build", 4) && started(&log, "build", 5));
}

#[tokio::test]
async fn a_late_completion_of_the_stopped_lap_is_refused() {
    let b = Bench::new().await;
    let id = create_run(&b.daemon, "relap").await;
    b.open(&id, "1");
    b.check_running(&id, 2).await;

    b.retry_gen(&id).await;
    // A surviving old `check#2` process may now end and try to complete.
    b.open(&id, "2");
    tokio::time::sleep(Duration::from_secs(3)).await;
    b.open(&id, "all");
    b.rests_at(&id, "awaiting_user", 5).await;

    let log = b.events(&id).await;
    let stopped = position(&log, "node_stopped", "check", 2).expect("check#2 stopped");
    assert!(
        !log.iter()
            .skip(stopped)
            .any(|e| e["kind"] == "node_completed" && e["node_id"] == "check" && e["iter"] == 2),
        "check#2 completed after its stop: {log:#?}"
    );
    let iters: Vec<i64> = laps(&log).into_iter().map(|(i, _, _)| i).collect();
    assert_eq!(iters, vec![1, 2, 3, 4, 5], "{log:#?}");
}

#[tokio::test]
async fn a_loop_ended_by_hand_opens_again_on_retry() {
    let b = Bench::new().await;
    let id = create_run(&b.daemon, "relap").await;
    b.open(&id, "1");
    b.check_running(&id, 2).await;
    let (status, body) = post_json(
        &b.daemon,
        &format!("/runs/{id}/commands"),
        serde_json::json!({ "kind": "end_region", "region_id": "build_loop" }),
    )
    .await;
    assert_eq!(status, 200, "end_region: {body}");
    assert_eq!(b.run(&id).await["loop_states"]["build_loop"]["done"], true);

    b.retry_gen(&id).await;
    let run = b.run(&id).await;
    assert_eq!(loop_at(&run), (3, 5));
    assert_eq!(run["loop_states"]["build_loop"]["done"], false, "{run}");

    b.open(&id, "all");
    b.rests_at(&id, "awaiting_user", 5).await;
    assert!(started(&b.events(&id).await, "build", 4));
}

#[tokio::test]
async fn the_retry_preview_still_counts_the_loop_members() {
    let b = Bench::new().await;
    let id = create_run(&b.daemon, "relap").await;
    b.open(&id, "1");
    b.check_running(&id, 2).await;

    let preview = b
        .daemon
        .get_json(&format!("/runs/{id}/nodes/gen/retry/preview"))
        .await;
    assert_eq!(
        preview["downstream"],
        serde_json::json!(["build", "check", "end"])
    );
    assert_eq!(
        preview["with_artifacts"],
        serde_json::json!(["build", "check"])
    );
    assert_eq!(preview["affected_count"], 2);
    b.open(&id, "all");
}
