//! The cost of a node on a Runner an extension provides, read while it runs
//! (CORE-440): the fold reads the transcript the Runner relays into the
//! daemon's mirror.
//!
//! - an interactive node that waits on the Runner: the Run's cost (its
//!   detail, `pdo run status`) rises with what the session writes;
//! - a message the transcript replays is counted once, a line cut at the end
//!   of a delta is left out until it is whole;
//! - the link cut, then back: what was written meanwhile counts, once;
//! - after the Fin de nœud, the cost is the whole transcript's, and Stats
//!   count the Run as a Run on the embedded Runner;
//! - a loop capped at a cost its lap on the Runner exceeds parks the Run
//!   « budget reached » at its re-entry, as on the embedded Runner.

use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::flow::post_json;
use crate::common::TestDaemon;
use crate::provided_runner::{
    agent_fixture, create_run, fixture_of, runner_worktree, wait_for, wait_node, PIPELINE,
};
use crate::test_extension::runners::RUNNER;

/// The tail of the agent session on the Runner: waits for `GO`, completes,
/// keeps its session.
const WAIT_THEN_COMPLETE: &str = "while [ ! -f GO ]; do sleep 0.05; done; pdo complete; sleep 600";

/// One assistant message of 1 MTok of opus input: $5.
fn five_dollars(id: &str) -> String {
    format!(
        "{{\"type\":\"assistant\",\"requestId\":\"r-{id}\",\"message\":{{\"id\":\"{id}\",\
         \"model\":\"claude-opus-4-8\",\"usage\":{{\"input_tokens\":1000000,\"output_tokens\":0}}}}}}\n"
    )
}

async fn cost(daemon: &TestDaemon, run_id: &str) -> Option<f64> {
    daemon.get_json(&format!("/runs/{run_id}")).await["cost"]["usd"].as_f64()
}

/// How long a cost may take to read right. A delta lost while the link is
/// cut is sent again after a wait that doubles with each send left
/// unanswered, up to 60 beats of the relay (12 s at the test's 200 ms):
/// on a loaded machine the beats slow down, and 20 s were not enough.
const COST_WAIT: Duration = Duration::from_secs(60);

/// Until the Run's cost is `usd`, or fail with what it read.
async fn until_cost(daemon: &TestDaemon, run_id: &str, usd: f64, what: &str) {
    let deadline = Instant::now() + COST_WAIT;
    loop {
        let read = cost(daemon, run_id).await;
        if read.is_some_and(|read| (read - usd).abs() < 1e-9) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{what}: the Run costs {read:?}, expected {usd}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// `pdo run status --json` through the real binary, out of any session.
async fn status(daemon: &TestDaemon, run_id: &str) -> Value {
    let (url, run_id) = (daemon.url(), run_id.to_string());
    let output = tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_pdo"));
        cmd.args(["run", "status", &run_id, "--json"]);
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("PDO_") {
                cmd.env_remove(key);
            }
        }
        cmd.env("PDO_DAEMON_URL", &url).output().unwrap()
    })
    .await
    .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

// Several threads: during the cut, the daemon waits for replies that never come, each on the
// thread that asked. On a loaded machine, that froze the test's single thread for 40 to 80 s.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_cost_of_a_node_on_the_runner_rises_while_it_runs_and_ends_as_its_whole_transcript() {
    let f = agent_fixture(WAIT_THEN_COMPLETE).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    let project = f
        .daemon
        .repo_root()
        .join("runner-home/.claude/projects")
        .join(pdo_harness::claude_transcript::encode_working_dir(&clone));
    std::fs::create_dir_all(&project).unwrap();
    let file = project.join(format!("{sid}.jsonl"));
    let append = |text: &str| {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    };

    // The node waits on the Runner: its cost reads already, and rises.
    append(&five_dollars("m1"));
    until_cost(&f.daemon, &run_id, 5.0, "while the node waits").await;
    let line = status(&f.daemon, &run_id).await;
    assert_eq!(line["cost_usd"], json!(5.0), "{line}");
    assert_eq!(line["nodes_running"], json!(1), "{line}");

    // A replayed message counts once.
    append(&five_dollars("m1"));
    append(&five_dollars("m2"));
    until_cost(&f.daemon, &run_id, 10.0, "after a replay").await;

    // The link cut while the session writes, then back.
    let route = format!("/ext/test/runners/{RUNNER}/cut");
    let cut = |on: bool| post_json(&f.daemon, &route, json!({ "cut": on }));
    assert_eq!(cut(true).await.0, 200);
    append(&five_dollars("m3"));
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(cut(false).await.0, 200);
    until_cost(&f.daemon, &run_id, 15.0, "after the cut").await;

    // A line the session is still writing is left out, not a failure.
    let m4 = five_dollars("m4");
    let (head, tail) = m4.split_at(40);
    append(head);
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    assert_eq!(cost(&f.daemon, &run_id).await, Some(15.0));
    append(tail);
    until_cost(&f.daemon, &run_id, 20.0, "once the line is whole").await;

    // The Fin de nœud: the whole transcript's cost, nothing twice.
    let out = clone.join(".pdo/artifacts/w/iter-1/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("output.md"), "done\n").unwrap();
    std::fs::write(clone.join("GO"), "").unwrap();
    wait_node(&f.daemon, &run_id, "w", "completed").await;
    until_cost(&f.daemon, &run_id, 20.0, "after the Fin de nœud").await;

    // Stats count it as a Run on the embedded Runner.
    let stats = f
        .daemon
        .get_json("/stats/cost?from=1970-01-01T00:00:00Z&to=2100-01-01T00:00:00Z&bucket=day")
        .await;
    let pipeline = stats["by_pipeline"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == PIPELINE)
        .cloned()
        .unwrap_or_else(|| panic!("no row for the Run's pipeline: {stats:#}"));
    assert!(
        pipeline["usd"]
            .as_f64()
            .is_some_and(|usd| (usd - 20.0).abs() < 1e-9),
        "{pipeline:#}"
    );
}

/// `start → w → c ⟲ → end`, `w` an agent and `c` a script in a loop capped
/// at $1.
const CAPPED_YAML: &str = r#"name: two-on-runner
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: w
    name: w
    type: agent
    isolated_worktree: false
    outputs:
      - name: out
  - id: c
    name: c
    type: script
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: w, port: in }
  - source: { node: w, port: out }
    target: { node: c, port: in }
  - source: { node: c, port: out }
    target: { node: end, port: result }
    when: { iter: { gte: 3 } }
  - source: { node: c, port: out }
    target: { node: w, port: in }
    else: true
loops:
  - id: spend
    kind: bounded
    members: [c, w]
    max_iter: 3
    max_cost_usd: 1
"#;

#[tokio::test]
async fn a_loop_on_the_runner_past_its_cost_cap_parks_the_run_at_its_re_entry() {
    let f = fixture_of(
        CAPPED_YAML,
        vec![
            ("w", "spend".to_string()),
            ("c", crate::provided_runner::script("c")),
        ],
        |setup| {
            setup.tmux_cmd = Some(WAIT_THEN_COMPLETE.to_string());
            setup.completion_wait_ms = 1_500;
        },
    )
    .await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    let project = f
        .daemon
        .repo_root()
        .join("runner-home/.claude/projects")
        .join(pdo_harness::claude_transcript::encode_working_dir(&clone));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join(format!("{sid}.jsonl")), five_dollars("m1")).unwrap();
    // The spend reads while the lap runs.
    until_cost(&f.daemon, &run_id, 5.0, "while the lap runs").await;

    let out = clone.join(".pdo/artifacts/w/iter-1/out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("output.md"), "done\n").unwrap();
    std::fs::write(clone.join("GO"), "").unwrap();
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run parked at its cost cap",
        Duration::from_secs(60),
        |r| r["status"] == "awaiting_user" || r["status"] == "failed" || r["status"] == "completed",
    )
    .await;
    assert_eq!(run["status"], "awaiting_user", "{run:#}");
    assert_eq!(
        run["awaiting_reason_code"], "region_budget_exhausted",
        "{run:#}"
    );
    assert_eq!(run["loop_costs"]["spend"]["usd"], json!(5.0), "{run:#}");
    let started = crate::provided_runner::events(&f.daemon, &run_id)
        .await
        .into_iter()
        .filter(|e| e["kind"] == "node_started" && e["node_id"] == "w")
        .count();
    assert_eq!(started, 1, "no second lap past the cap");
}
