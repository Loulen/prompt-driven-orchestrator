//! CORE-722, what leads to a collection and what it leads to: a collection fed by
//! two nodes waits for both and plays the list of the one that carries it; one
//! behind a loop out of laps still holds the node after it, which a raised cap
//! would otherwise find already run, without the items.
//!
//! Real daemon, real `script` nodes, which read what to write in files the test
//! changes between two tries.

use std::path::Path;

use serde_json::{json, Value};

use crate::common::flow::{
    create_run, git_init, post_json, wait_node_status, wait_run, wait_run_status, worktree,
    write_pipeline,
};
use crate::common::{ensure_pdo_on_path, TestDaemon};

/// `planner` carries the list; `context` feeds `work` too, or goes to `other`.
const TWO_FEEDERS: &str = r#"name: feeders
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: planner, name: planner, type: script, outputs: [{ name: out }] }
  - { id: context, name: context, type: script, outputs: [{ name: out }] }
  - { id: work, name: work, type: script, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: other, name: other, type: script, outputs: [{ name: out }] }
  - { id: sum, name: sum, type: script, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: planner, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: context, port: task } }
  - { source: { node: planner, port: out }, target: { node: work, port: plan } }
  - { source: { node: context, port: out }, target: { node: work, port: notes }, when: { route: { eq: go } } }
  - { source: { node: context, port: out }, target: { node: other, port: in }, else: true }
  - { source: { node: work, port: out }, target: { node: sum, port: parts } }
  - { source: { node: sum, port: out }, target: { node: end, port: result } }
loops:
  - { id: fan, kind: collection, over: topics, members: [work] }
"#;

/// `planner` lists for `other`, a collection that feeds `work`; `context` lists
/// too, and leads nowhere.
const CHAINED: &str = r#"name: chained
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: planner, name: planner, type: script, outputs: [{ name: out }] }
  - { id: context, name: context, type: script, outputs: [{ name: out }] }
  - { id: other, name: other, type: script, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: work, name: work, type: script, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: sum, name: sum, type: script, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: planner, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: context, port: task } }
  - { source: { node: planner, port: out }, target: { node: other, port: plan } }
  - { source: { node: other, port: out }, target: { node: work, port: notes } }
  - { source: { node: work, port: out }, target: { node: sum, port: parts } }
  - { source: { node: sum, port: out }, target: { node: end, port: result } }
loops:
  - { id: pre, kind: collection, over: topics, members: [other] }
  - { id: fan, kind: collection, over: topics, members: [work] }
"#;

/// The loop `build -> check`, one lap, leads to the collection on PASS; `side`
/// feeds `sum` beside it.
const BEHIND_A_LOOP: &str = r#"name: behind
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: build, name: build, type: script, outputs: [{ name: out }] }
  - { id: planner, name: check, type: script, outputs: [{ name: out }] }
  - { id: context, name: side, type: script, outputs: [{ name: out }] }
  - { id: work, name: work, type: script, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: sum, name: sum, type: script, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - { source: { node: start, port: user_prompt }, target: { node: build, port: task } }
  - { source: { node: start, port: user_prompt }, target: { node: context, port: task } }
  - { source: { node: build, port: out }, target: { node: planner, port: code } }
  - { source: { node: planner, port: out }, target: { node: build, port: review }, when: { verdict: { eq: FAIL } } }
  - { source: { node: planner, port: out }, target: { node: work, port: plan }, when: { verdict: { eq: PASS } } }
  - { source: { node: work, port: out }, target: { node: sum, port: parts } }
  - { source: { node: context, port: out }, target: { node: sum, port: more } }
  - { source: { node: sum, port: out }, target: { node: end, port: result } }
loops:
  - { id: lp, kind: bounded, members: [build, planner], max_iter: 1 }
  - { id: fan, kind: collection, over: topics, members: [work] }
"#;

/// Each node writes the file of its name as its output, once nothing holds it.
fn seed(repo: &Path, dir: &Path) -> anyhow::Result<()> {
    let head = format!(
        "#!/usr/bin/env bash\nset -euo pipefail\nd='{}'\n",
        dir.display()
    );
    let says = |node: &str| {
        format!(
            "{head}while [ -f \"$d/hold-{node}\" ]; do sleep 0.1; done\n\
             cat \"$d/{node}\" > \"$PDO_OUTPUT_OUT\"\n"
        )
    };
    let work = format!("{head}printf '%s\\n' \"${{PDO_ITEM:-no item}}\" > \"$PDO_OUTPUT_OUT\"\n");
    let sum = format!(
        "{head}: > \"$PDO_OUTPUT_OUT\"\n\
         while read -r part; do\n  if [ -n \"$part\" ]; then cat \"$part\" >> \"$PDO_OUTPUT_OUT\"; fi\n\
         done <<< \"${{PDO_INPUT_PARTS:-}}\"\n"
    );
    // Out of laps, the loop leaves for the collection by its last edge.
    let at_the_last_lap = BEHIND_A_LOOP
        .replace("max_iter: 1", "max_iter: 2")
        .replace("{ verdict: { eq: PASS } }", "{ iter: { gte: 2 } }");
    for (name, yaml) in [
        ("feeders", TWO_FEEDERS),
        ("chained", CHAINED),
        ("behind", BEHIND_A_LOOP),
        ("last-lap", &at_the_last_lap),
    ] {
        write_pipeline(repo, name, yaml)?;
        let prompts = repo.join(format!(".pdo/pipelines/{name}.prompts"));
        for node in ["planner", "context", "build", "other"] {
            std::fs::write(prompts.join(format!("{node}.md")), says(node))?;
        }
        std::fs::write(prompts.join("work.md"), &work)?;
        std::fs::write(prompts.join("sum.md"), &sum)?;
    }
    for node in ["build", "other"] {
        std::fs::write(dir.join(node), "done\n")?;
    }
    git_init(repo)
}

struct Bench {
    daemon: TestDaemon,
    dir: tempfile::TempDir,
    run_id: String,
}

impl Bench {
    /// Start a Run of `pipeline`, `planner` and `context` writing these fields,
    /// `held` waiting.
    async fn start(pipeline: &str, planner: &str, context: &str, held: Option<&str>) -> Self {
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
        bench.gives("planner", planner);
        bench.gives("context", context);
        if let Some(node) = held {
            std::fs::write(bench.dir.path().join(format!("hold-{node}")), "").unwrap();
        }
        bench.run_id = create_run(&bench.daemon, pipeline).await;
        bench
    }

    fn gives(&self, node: &str, fields: &str) {
        let output = format!("---\n{fields}\n---\nbody\n");
        std::fs::write(self.dir.path().join(node), output).unwrap();
    }

    fn release(&self, node: &str) {
        std::fs::remove_file(self.dir.path().join(format!("hold-{node}"))).unwrap();
    }

    async fn reaches(&self, node: &str, status: &str) {
        wait_node_status(&self.daemon, &self.run_id, node, status).await;
    }

    async fn post(&self, path: &str, body: Value) {
        let path = format!("/runs/{}/{path}", self.run_id);
        let (status, answer) = post_json(&self.daemon, &path, body).await;
        assert_eq!(status, 200, "{path}: {answer}");
    }

    /// The Run ends with `alpha` and `beta` played, and read by `sum`, once since
    /// the `from`th event.
    async fn completes_with_both_items(&self, from: usize) {
        let run = wait_run_status(&self.daemon, &self.run_id, "completed").await;
        let total =
            worktree(&self.daemon, &self.run_id).join(".pdo/artifacts/sum/iter-1/out/output.md");
        assert_eq!(
            std::fs::read_to_string(total).unwrap(),
            "alpha\nbeta\n",
            "{run:#}"
        );
        let events = self.events().await;
        let started = |node: &str| {
            let of = |e: &&Value| e["kind"] == "node_started" && e["node_id"] == node;
            events[from..].iter().filter(of).count()
        };
        assert_eq!((started("work"), started("sum")), (2, 1));
    }

    async fn events(&self) -> Vec<Value> {
        let path = format!("/runs/{}/events", self.run_id);
        let events = self.daemon.get_json(&path).await;
        events.as_array().unwrap().clone()
    }
}

const LIST: &str = "topics: [alpha, beta]";

#[tokio::test]
async fn a_collection_waits_for_both_its_feeders_whichever_ends_first() {
    let play = |first: &'static str, last: &'static str| async move {
        let run = Bench::start("feeders", LIST, "route: go", Some(last)).await;
        run.reaches(first, "completed").await;
        run.release(last);
        run.completes_with_both_items(0).await;
    };
    tokio::join!(play("context", "planner"), play("planner", "context"));
}

/// The Retry of the feeder without the list, which still leads to the collection,
/// then no longer does: the list of the other one is played whole both times.
#[tokio::test]
async fn a_retry_of_the_feeder_without_the_list_plays_the_list_again() {
    let run = Bench::start("feeders", LIST, "route: go", None).await;
    run.completes_with_both_items(0).await;
    for route in ["route: go", "route: around"] {
        run.gives("context", route);
        let before = run.events().await.len();
        run.post("nodes/context/retry", json!({})).await;
        run.completes_with_both_items(before).await;
    }
}

/// The loop of `behind` out of its only lap, on a FAIL that lists the items:
/// parked, the collection skipped, `side` over.
async fn out_of_laps() -> Bench {
    let run = Bench::start(
        "behind",
        &format!("verdict: FAIL\n{LIST}"),
        "note: side",
        None,
    )
    .await;
    wait_run(&run.daemon, &run.run_id, "the loop is out of laps", |r| {
        r["status"] == "awaiting_user"
            && r["nodes"]["work"]["status"] == "skipped"
            && r["nodes"]["context"]["status"] == "completed"
    })
    .await;
    run
}

impl Bench {
    /// The loop gets one more lap, and passes.
    async fn passes_at_one_more_lap(&self) {
        self.gives("planner", &format!("verdict: PASS\n{LIST}"));
        let bump = json!({ "kind": "bump_region", "region_id": "lp", "additional_iter": 1 });
        self.post("commands", bump).await;
        self.completes_with_both_items(0).await;
    }
}

#[tokio::test]
async fn a_collection_behind_a_loop_given_one_more_lap_is_read_by_what_follows() {
    out_of_laps().await.passes_at_one_more_lap().await;
}

/// The Retry of `side` takes the Run out of its park, and the collection is
/// skipped again while the Run is at work: the lap that comes then still plays it.
#[tokio::test]
async fn a_retry_beside_a_loop_out_of_laps_loses_no_item_of_the_lap_given_after() {
    let run = out_of_laps().await;
    let skipped = |events: &[Value]| {
        let of = |e: &&Value| e["kind"] == "node_completed" && e["node_id"] == "work";
        events.iter().filter(of).count()
    };
    let before = skipped(&run.events().await);
    run.post("nodes/context/retry", json!({})).await;
    run.reaches("context", "completed").await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    while skipped(&run.events().await) == before {
        assert!(tokio::time::Instant::now() < deadline, "not skipped again");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    run.passes_at_one_more_lap().await;
}

/// The edge back is read before the one that leaves: the exit plays the list too.
#[tokio::test]
async fn a_loop_that_leaves_for_a_collection_at_its_last_lap_plays_the_whole_list() {
    let refused = format!("verdict: FAIL\n{LIST}");
    let run = Bench::start("last-lap", &refused, "note: side", None).await;
    run.completes_with_both_items(0).await;
}

/// From the loop, as the park of the Run proposes, or from the node that closed
/// its lap.
#[tokio::test]
async fn a_route_forced_into_a_collection_plays_the_whole_list() {
    let forced_from = |from: &'static str| async move {
        let run = out_of_laps().await;
        let route = json!({ "kind": "force_route", "from": from, "target": "work" });
        run.post("commands", route).await;
        run.completes_with_both_items(0).await;
    };
    tokio::join!(forced_from("lp"), forced_from("planner"));
}

/// Forced from `context`, over on its other branch with a list of its own, while
/// `planner` is at work: the route replaces the condition of its edge, not the
/// wait for the other producer, whose list comes first in the pipeline.
#[tokio::test]
async fn a_route_forced_into_a_collection_waits_for_the_producer_still_at_work() {
    let around = "route: around\ntopics: [gamma]";
    let run = Bench::start("feeders", LIST, around, Some("planner")).await;
    run.reaches("other", "completed").await;
    let route = json!({ "kind": "force_route", "from": "context", "target": "work" });
    run.post("commands", route).await;

    let events = run.events().await;
    let of_the_items = |e: &&Value| {
        e["node_id"] == "work" || e["kind"].as_str().unwrap().starts_with("collection")
    };
    let early: Vec<_> = events.iter().filter(of_the_items).collect();
    assert!(early.is_empty(), "started before planner ended: {early:#?}");

    run.release("planner");
    run.completes_with_both_items(0).await;
}

/// The last producer to end is a collection: its barrier plays the list of the
/// route, forced from a node without an edge to `work`.
#[tokio::test]
async fn a_route_forced_into_a_collection_waits_for_the_items_of_another_one() {
    let run = Bench::start("chained", "topics: [one]", LIST, Some("other")).await;
    run.reaches("context", "completed").await;
    run.reaches("other", "running").await;
    let route = json!({ "kind": "force_route", "from": "context", "target": "work" });
    run.post("commands", route).await;
    run.release("other");
    run.completes_with_both_items(0).await;
}
