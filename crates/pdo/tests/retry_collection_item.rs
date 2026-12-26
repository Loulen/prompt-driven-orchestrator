//! CORE-644: a Retry in a collection replays the item it is asked for, and it
//! alone. The other items keep their results and their sessions, no lap without
//! an item is ever started, what follows the collection runs again once that
//! item has ended, and the Run then ends.
//!
//! Before the fix, the Retry deleted the results of every item, started one lap
//! too many, without an item, and the Run never completed.
//!
//! Real daemon, real `script` nodes. `work` blocks on a gate file keyed by Run,
//! lap **and** try, so a session that outlives its stop never takes the gate of
//! the next try, and it writes down the item it was given.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::cli_operator::pdo;
use crate::common::flow::{
    self, create_run, git_init, post_json, session_name, tmux_session_exists, wait_run,
    wait_run_status, worktree, write_pipeline,
};
use crate::common::{ensure_pdo_on_path, TestDaemon};

/// `planner -> work, once per topic -> sum -> end`.
fn items_yaml(name: &str, isolated: bool) -> String {
    format!(
        r#"name: {name}
version: "1.0"
nodes:
  - {{ id: start, name: Start, type: start, outputs: [{{ name: user_prompt }}] }}
  - {{ id: planner, name: planner, type: script, outputs: [{{ name: plan }}] }}
  - {{ id: work, name: work, type: script, isolated_worktree: {isolated}, outputs: [{{ name: out }}] }}
  - {{ id: sum, name: sum, type: script, outputs: [{{ name: total }}] }}
  - {{ id: end, name: End, type: end, inputs: [{{ name: result }}] }}
edges:
  - {{ source: {{ node: start, port: user_prompt }}, target: {{ node: planner, port: task }} }}
  - {{ source: {{ node: planner, port: plan }}, target: {{ node: work, port: plan }} }}
  - {{ source: {{ node: work, port: out }}, target: {{ node: sum, port: parts }} }}
  - {{ source: {{ node: sum, port: total }}, target: {{ node: end, port: result }} }}
loops:
  - {{ id: fan, kind: collection, over: topics, members: [work] }}
"#
    )
}

/// The same collection, then the bounded loop `sum`, `check`.
const THEN_LOOP: &str = r#"name: then-loop
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: planner, name: planner, type: script, outputs: [{ name: plan }] }
  - { id: work, name: work, type: script, outputs: [{ name: out }] }
  - { id: sum, name: sum, type: script, outputs: [{ name: total }] }
  - { id: check, name: check, type: script, outputs: [{ name: review }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: planner, port: task } }
  - { source: { node: planner, port: plan }, target: { node: work, port: plan } }
  - { source: { node: work, port: out }, target: { node: sum, port: parts } }
  - { source: { node: sum, port: total }, target: { node: check, port: total } }
  - source: { node: check, port: review }
    target: { node: sum, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: check, port: review }
    target: { node: end, port: result }
    when: { verdict: { eq: PASS } }
loops:
  - { id: fan, kind: collection, over: topics, members: [work] }
  - { id: lap, kind: bounded, members: [sum, check], max_iter: 3 }
"#;

const HEAD: &str = "#!/usr/bin/env bash\nset -euo pipefail\n";

fn seed(repo: &Path, gates: &Path) -> anyhow::Result<()> {
    let work = format!(
        "{HEAD}d='{}'/\"$PDO_RUN_ID\"\nmkdir -p \"$d\"\nk=\"$PDO_NODE_ITER\"\n\
         echo x >> \"$d/starts-$k\"\nn=$(grep -c x \"$d/starts-$k\")\n\
         while [ ! -f \"$d/$k-$n\" ]; do sleep 0.1; done\n\
         if [ -f \"$d/$k-$n-fails\" ]; then exit 1; fi\n\
         printf '%s, try %s\\n' \"${{PDO_ITEM:-no item}}\" \"$n\" | tee \"item-$k.txt\" \
         > \"$PDO_OUTPUT_OUT\"\n",
        gates.display()
    );
    let sum = format!(
        "{HEAD}while read -r part; do cat \"$part\"; done <<< \"$PDO_INPUT_PARTS\" \
         > \"$PDO_OUTPUT_TOTAL\"\n"
    );
    // FAIL on the first lap, PASS from the second one on.
    let check = format!(
        "{HEAD}v=PASS\nif [ \"$PDO_NODE_ITER\" = 1 ]; then v=FAIL; fi\n\
         printf -- '---\\nverdict: %s\\n---\\n' \"$v\" > \"$PDO_OUTPUT_REVIEW\"\n"
    );
    for (name, yaml, topics) in [
        ("one", items_yaml("one", false), "alpha"),
        ("two", items_yaml("two", false), "alpha, beta"),
        ("three", items_yaml("three", false), "alpha, beta, gamma"),
        ("isolated", items_yaml("isolated", true), "alpha, beta"),
        ("then-loop", THEN_LOOP.to_string(), "alpha, beta"),
    ] {
        write_pipeline(repo, name, &yaml)?;
        let planner = format!(
            "{HEAD}printf -- '---\\ntopics: [{topics}]\\n---\\nplan\\n' > \"$PDO_OUTPUT_PLAN\"\n"
        );
        let prompts = repo.join(format!(".pdo/pipelines/{name}.prompts"));
        std::fs::create_dir_all(&prompts)?;
        std::fs::write(prompts.join("planner.md"), planner)?;
        std::fs::write(prompts.join("work.md"), &work)?;
        std::fs::write(prompts.join("sum.md"), &sum)?;
        std::fs::write(prompts.join("check.md"), &check)?;
    }
    git_init(repo)
}

/// A Run of one of the pipelines above, whose items are all at work.
struct Items {
    daemon: TestDaemon,
    gates: tempfile::TempDir,
    run_id: String,
}

impl Items {
    async fn of(pipeline: &str, items: i64) -> Self {
        ensure_pdo_on_path();
        let gates = tempfile::tempdir().unwrap();
        let path = gates.path().to_path_buf();
        let daemon = TestDaemon::spawn(move |repo| seed(repo, &path))
            .await
            .unwrap();
        let run_id = create_run(&daemon, pipeline).await;
        let run = Self {
            daemon,
            gates,
            run_id,
        };
        for item in 1..=items {
            run.at_work(item, 1).await;
        }
        run
    }

    fn gate(&self, name: &str) -> PathBuf {
        self.gates.path().join(&self.run_id).join(name)
    }

    /// Wait until the script of `item` runs for the `n`th time.
    async fn at_work(&self, item: i64, n: usize) {
        let starts = self.gate(&format!("starts-{item}"));
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while std::fs::read_to_string(&starts).map_or(0, |s| s.lines().count()) < n {
            assert!(
                std::time::Instant::now() < deadline,
                "item {item} never started {n} time(s): {}",
                self.run().await
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// The `n`th try of `item` ends its work.
    async fn finish(&self, item: i64, n: usize) {
        self.let_end(item, n);
        wait_run(&self.daemon, &self.run_id, "the item is done", |run| {
            lap(run, item) == "completed"
        })
        .await;
    }

    fn let_end(&self, item: i64, n: usize) {
        std::fs::write(self.gate(&format!("{item}-{n}")), "").unwrap();
    }

    /// The `n`th try of `item` fails, and the Run waits for its user.
    async fn fail(&self, item: i64, n: usize) {
        std::fs::write(self.gate(&format!("{item}-{n}-fails")), "").unwrap();
        self.let_end(item, n);
        wait_run(&self.daemon, &self.run_id, "the item failed", |run| {
            lap(run, item) == "failed" && run["status"] == "awaiting_user"
        })
        .await;
    }

    async fn run(&self) -> Value {
        let path = format!("/runs/{}", self.run_id);
        self.daemon.get_json(&path).await
    }

    async fn retry_with(&self, body: Value) -> Value {
        let path = format!("/runs/{}/nodes/work/retry", self.run_id);
        let (status, answer) = post_json(&self.daemon, &path, body.clone()).await;
        assert_eq!(status, 200, "Retry {body}: {answer}");
        answer
    }

    async fn retry(&self, item: i64) -> Value {
        let answer = self.retry_with(json!({ "iter": item })).await;
        assert_eq!(answer["iter"], item, "{answer}");
        answer
    }

    /// Kill the session of `item` under the daemon, which then sees it dead.
    async fn die(&self, item: i64) {
        let session = session_name(&self.run_id, "work", item);
        let killed = std::process::Command::new("tmux")
            .args(["-L", &self.daemon.tmux_socket(), "kill-session", "-t"])
            .arg(format!("={session}"))
            .status()
            .unwrap();
        assert!(killed.success(), "kill-session {session}");
        self.daemon.run_stale_detection_tick().await;
        let run = self.run().await;
        assert_eq!(lap(&run, item), "interrupted", "{run:#}");
    }

    fn artifact(&self, path: &str) -> PathBuf {
        worktree(&self.daemon, &self.run_id)
            .join(".pdo/artifacts")
            .join(path)
    }

    /// What `item` wrote.
    fn result(&self, item: i64) -> String {
        let path = self.artifact(&format!("work/iter-{item}/out/output.md"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// How many times `item` was started.
    async fn starts(&self, item: i64) -> usize {
        let path = format!("/runs/{}/events", self.run_id);
        let events = self.daemon.get_json(&path).await;
        let of_item =
            |e: &&Value| e["kind"] == "node_started" && e["node_id"] == "work" && e["iter"] == item;
        events.as_array().unwrap().iter().filter(of_item).count()
    }

    /// The Run ends, with no lap beside its items, and lap `sum_lap` of `sum`
    /// read `total`.
    async fn completes_with(&self, sum_lap: i64, total: &str) {
        let run = wait_run_status(&self.daemon, &self.run_id, "completed").await;
        let items = total.lines().count();
        assert_eq!(laps(&run), vec!["completed"; items], "{run:#}");
        let read = self.artifact(&format!("sum/iter-{sum_lap}/total/output.md"));
        assert_eq!(std::fs::read_to_string(read).unwrap(), total);
    }
}

/// The status of each lap of `work`, in order.
fn laps(run: &Value) -> Vec<&str> {
    let laps = run["nodes"]["work"]["iterations"].as_array();
    laps.into_iter()
        .flatten()
        .map(|lap| lap["status"].as_str().unwrap_or_default())
        .collect()
}

/// The status of lap `iter` of `work`.
fn lap(run: &Value, iter: i64) -> &str {
    let laps = run["nodes"]["work"]["iterations"].as_array();
    laps.into_iter()
        .flatten()
        .find(|lap| lap["iter"] == iter)
        .map_or("", |lap| lap["status"].as_str().unwrap_or_default())
}

#[tokio::test]
async fn the_item_at_work_starts_again_and_the_finished_one_is_kept() {
    let run = Items::of("two", 2).await;
    run.finish(1, 1).await;

    run.retry(2).await;
    run.at_work(2, 2).await;
    assert_eq!(laps(&run.run().await), ["completed", "running"]);
    assert_eq!(run.result(1), "alpha, try 1\n");

    run.let_end(2, 2);
    run.completes_with(1, "alpha, try 1\nbeta, try 2\n").await;
    assert_eq!(run.starts(1).await, 1);
}

#[tokio::test]
async fn the_first_item_starts_again_behind_a_finished_one() {
    let run = Items::of("two", 2).await;
    run.finish(2, 1).await;

    run.retry(1).await;
    run.at_work(1, 2).await;
    assert_eq!(laps(&run.run().await), ["running", "completed"]);

    run.let_end(1, 2);
    run.completes_with(1, "alpha, try 2\nbeta, try 1\n").await;
}

#[tokio::test]
async fn a_finished_run_replays_one_item_then_what_follows() {
    let run = Items::of("two", 2).await;
    run.let_end(1, 1);
    run.let_end(2, 1);
    run.completes_with(1, "alpha, try 1\nbeta, try 1\n").await;

    run.retry(1).await;
    run.at_work(1, 2).await;
    let now = run.run().await;
    assert_eq!(now["status"], "running", "{now:#}");
    assert!(now["nodes"]["sum"].is_null(), "it waits: {now:#}");

    run.let_end(1, 2);
    run.completes_with(1, "alpha, try 2\nbeta, try 1\n").await;
    assert_eq!(run.starts(2).await, 1);
}

#[tokio::test]
async fn the_other_items_at_work_are_left_alone() {
    let run = Items::of("three", 3).await;
    run.retry(2).await;
    run.at_work(2, 2).await;
    for item in [1, 3] {
        let session = session_name(&run.run_id, "work", item);
        assert!(tmux_session_exists(&run.daemon, &session), "item {item}");
    }
    assert_eq!(laps(&run.run().await), ["running"; 3]);

    run.finish(1, 1).await;
    run.finish(3, 1).await;
    run.let_end(2, 2);
    run.completes_with(1, "alpha, try 1\nbeta, try 2\ngamma, try 1\n")
        .await;
    assert_eq!((run.starts(1).await, run.starts(3).await), (1, 1));
}

#[tokio::test]
async fn without_an_item_the_last_one_starts_again() {
    let run = Items::of("two", 2).await;
    run.finish(1, 1).await;
    let answer = run.retry_with(json!({})).await;
    assert_eq!(answer["iter"], 2, "{answer}");
    run.at_work(2, 2).await;
    run.let_end(2, 2);
    run.completes_with(1, "alpha, try 1\nbeta, try 2\n").await;
}

/// The canvas and `pdo node retry` send no body at all without an item.
#[tokio::test]
async fn a_list_of_one_item_starts_again_with_its_item() {
    let run = Items::of("one", 1).await;
    let url = format!("{}/runs/{}/nodes/work/retry", run.daemon.url(), run.run_id);
    let answer = reqwest::Client::new().post(url).send().await.unwrap();
    assert_eq!(answer.status(), 200);
    run.at_work(1, 2).await;
    run.let_end(1, 2);
    run.completes_with(1, "alpha, try 2\n").await;
}

#[tokio::test]
async fn a_dead_item_starts_again_beside_a_finished_one() {
    let run = Items::of("two", 2).await;
    run.finish(2, 1).await;
    run.die(1).await;

    run.retry(1).await;
    run.at_work(1, 2).await;
    run.let_end(1, 2);
    run.completes_with(1, "alpha, try 2\nbeta, try 1\n").await;
}

#[tokio::test]
async fn the_run_still_waits_for_the_other_dead_item() {
    let run = Items::of("two", 2).await;
    run.die(1).await;
    run.die(2).await;

    run.retry(1).await;
    run.at_work(1, 2).await;
    run.finish(1, 2).await;
    run.daemon.run_stale_detection_tick().await;
    let now = run.run().await;
    assert_eq!(now["status"], "awaiting_user", "{now:#}");
    assert_eq!(laps(&now), ["completed", "interrupted"], "{now:#}");
    let reason = now["awaiting_reason"].as_str().unwrap_or_default();
    assert!(reason.contains("-work-iter-2 "), "{reason}");

    run.retry(2).await;
    run.at_work(2, 2).await;
    run.let_end(2, 2);
    run.completes_with(1, "alpha, try 2\nbeta, try 2\n").await;
}

/// The Retry lifts the wait the failure had put the Run in: once its own item
/// has ended, the Run waits for the user again, and says for which item.
#[tokio::test]
async fn the_run_still_waits_for_the_other_failed_item() {
    let run = Items::of("two", 2).await;
    run.fail(2, 1).await;
    run.finish(1, 1).await;

    run.retry(1).await;
    run.at_work(1, 2).await;
    run.daemon.run_stale_detection_tick().await;
    let now = run.run().await;
    assert_eq!(now["status"], "running", "item 1 is at work: {now:#}");

    run.finish(1, 2).await;
    run.daemon.run_stale_detection_tick().await;
    let now = run.run().await;
    assert_eq!(now["status"], "awaiting_user", "{now:#}");
    assert_eq!(laps(&now), ["completed", "failed"], "{now:#}");
    let reason = now["awaiting_reason"].as_str().unwrap_or_default();
    assert!(reason.ends_with("blocked behind: work item 2"), "{reason}");

    run.retry(2).await;
    run.at_work(2, 2).await;
    run.let_end(2, 2);
    run.completes_with(1, "alpha, try 2\nbeta, try 2\n").await;
}

/// The re-open of an ended Run used to drop the finished items with the dead one.
#[tokio::test]
async fn a_cancelled_run_keeps_the_finished_item_beside_the_dead_one() {
    let run = Items::of("two", 2).await;
    run.finish(1, 1).await;
    run.die(2).await;
    let path = format!("/runs/{}/commands", run.run_id);
    let (status, body) = post_json(&run.daemon, &path, json!({ "kind": "cancel_run" })).await;
    assert_eq!(status, 200, "cancel_run: {body}");

    run.retry(2).await;
    run.at_work(2, 2).await;
    run.let_end(2, 2);
    run.completes_with(1, "alpha, try 1\nbeta, try 2\n").await;
    assert_eq!(run.starts(1).await, 1);
}

/// The loop after the collection played two laps: it goes on at the third one.
#[tokio::test]
async fn a_loop_after_the_collection_goes_on_at_its_next_lap() {
    let run = Items::of("then-loop", 2).await;
    run.let_end(1, 1);
    run.let_end(2, 1);
    run.completes_with(2, "alpha, try 1\nbeta, try 1\n").await;

    run.retry(1).await;
    run.at_work(1, 2).await;
    run.let_end(1, 2);
    run.completes_with(3, "alpha, try 2\nbeta, try 1\n").await;
    let now = run.run().await;
    assert_eq!(now["loop_states"]["lap"]["current_iter"], 3, "{now:#}");
}

#[tokio::test]
async fn an_isolated_item_starts_again_in_its_own_worktree_and_delivers() {
    let run = Items::of("isolated", 2).await;
    run.let_end(1, 1);
    run.let_end(2, 1);
    run.completes_with(1, "alpha, try 1\nbeta, try 1\n").await;
    let branch = |item: i64| {
        let refs = flow::git(
            &worktree(&run.daemon, &run.run_id),
            &["for-each-ref", "--format=%(refname) %(objectname)"],
        );
        let of_item = format!("work-iter-{item} ");
        refs.lines()
            .find(|line| line.contains(&of_item))
            .map(str::to_string)
            .unwrap_or_else(|| panic!("no branch for item {item}: {refs}"))
    };
    let other = branch(2);

    let answer = run.retry(1).await;
    assert_eq!(answer["reused_sub_worktree"], true, "{answer}");
    run.at_work(1, 2).await;
    run.let_end(1, 2);
    run.completes_with(1, "alpha, try 2\nbeta, try 1\n").await;

    assert_eq!(branch(2), other, "the other item's branch does not move");
    let delivered = |item: i64| {
        let file = worktree(&run.daemon, &run.run_id).join(format!("item-{item}.txt"));
        std::fs::read_to_string(file).unwrap()
    };
    assert_eq!(delivered(1), "alpha, try 2\n");
    assert_eq!(delivered(2), "beta, try 1\n");
}

#[tokio::test]
async fn the_command_line_names_the_item() {
    let run = Items::of("two", 2).await;
    run.finish(1, 1).await;
    let id = run.run_id.as_str();
    let retry = |options: &[&'static str]| [&["node", "retry", id, "work"], options].concat();

    let of_1 = pdo(&run.daemon, &retry(&["--iter", "1", "--preview"])).await;
    assert_eq!(
        of_1.ok(),
        "retrying work invalidates end, sum (0 with artifacts)\n"
    );
    let of_the_last = pdo(&run.daemon, &retry(&["--preview"])).await;
    let ends = "it ends the live session of work iter 2\n";
    assert!(of_the_last.ok().ends_with(ends), "{}", of_the_last.stdout);

    let refused = pdo(&run.daemon, &retry(&["--iter", "3"])).await;
    assert_eq!(refused.code, Some(1), "{}", refused.stdout);
    let why = "node 'work' has no item 3: its items are 1 to 2";
    assert!(refused.stderr.contains(why), "{}", refused.stderr);

    let answer = pdo(&run.daemon, &retry(&["--iter", "1", "--json"])).await;
    assert_eq!(answer.json()["iter"], 1);
    run.at_work(1, 2).await;
    run.let_end(1, 2);
    run.let_end(2, 1);
    run.completes_with(1, "alpha, try 2\nbeta, try 1\n").await;
}
