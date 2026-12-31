//! CORE-645: a Run with no node alive and nothing left to start never stays
//! `running`: it waits for its user, and its reason says what it waits for.
//!
//! Real daemon, real `script` nodes, each one held until the test gives its
//! verdict for its lap ([`Bench::say`]). The silence the sweep waits for is
//! made by ageing the Run's events in the database.

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::flow::{
    create_run, git_init, post_json, wait_node_status, wait_run, wait_run_status, write_pipeline,
};
use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::waiting_node_resume::wait_creation_announced;

/// Waits for its verdict of this lap, then gives it as its output's.
const SCRIPT: &str = r#"#!/usr/bin/env bash
set -euo pipefail
gate="GATES/$PDO_RUN_ID/$PDO_NODE_ID-$PDO_NODE_ITER"
while [ ! -f "$gate" ]; do sleep 0.1; done
printf -- '---\nverdict: %s\n---\n' "$(cat "$gate")" > "$PDO_OUTPUT_OUT"
"#;

/// A pipeline of `script` nodes, `b!a` for one that requires what `a` gives it:
/// `a -> b`, or `a -> b PASS` for an edge that verdict fires; `members`, those of
/// its loop `lp`, of 3 laps.
fn pipeline(name: &str, nodes: &[&str], edges: &[&str], members: &str) -> String {
    let mut yaml = format!(
        "name: {name}\nversion: \"1.0\"\nnodes:\n\
         \x20 - {{ id: start, name: Start, type: start, outputs: [{{ name: user_prompt }}] }}\n\
         \x20 - {{ id: end, name: End, type: end, inputs: [{{ name: result }}] }}\n"
    );
    for node in nodes {
        let (id, inputs) = match node.split_once('!') {
            Some((id, from)) => (
                id,
                format!(", inputs: [{{ name: from_{from}, required: true }}]"),
            ),
            None => (*node, String::new()),
        };
        yaml += &format!(
            "  - {{ id: {id}, name: {id}, type: script{inputs}, outputs: [{{ name: out }}] }}\n"
        );
    }
    yaml += "edges:\n";
    for edge in edges {
        let words: Vec<&str> = edge.split_whitespace().collect();
        let (source, target) = (words[0], words[2]);
        let out = if source == "start" {
            "user_prompt"
        } else {
            "out"
        };
        let into = if target == "end" {
            "result".to_string()
        } else {
            format!("from_{source}")
        };
        let when = words.get(3).map_or(String::new(), |verdict| {
            format!(", when: {{ verdict: {{ eq: {verdict} }} }}")
        });
        yaml += &format!(
            "  - {{ source: {{ node: {source}, port: {out} }}, \
             target: {{ node: {target}, port: {into} }}{when} }}\n"
        );
    }
    if !members.is_empty() {
        yaml += &format!(
            "loops:\n  - {{ id: lp, kind: bounded, members: [{members}], max_iter: 3 }}\n"
        );
    }
    yaml
}

struct Bench {
    daemon: TestDaemon,
    gates: tempfile::TempDir,
    run: String,
}

impl Bench {
    /// A Run of the pipeline `name`, just launched.
    async fn launch(name: &str, nodes: &[&str], edges: &[&str], members: &str) -> Self {
        ensure_pdo_on_path();
        let gates = tempfile::tempdir().unwrap();
        let script = SCRIPT.replace("GATES", &gates.path().to_string_lossy());
        let yaml = pipeline(name, nodes, edges, members);
        let seed = |repo: &Path| {
            write_pipeline(repo, name, &yaml)?;
            let prompts = repo.join(format!(".pdo/pipelines/{name}.prompts"));
            std::fs::create_dir_all(&prompts)?;
            for node in nodes {
                let id = node.split('!').next().unwrap();
                std::fs::write(prompts.join(format!("{id}.md")), &script)?;
            }
            git_init(repo)
        };
        let daemon = TestDaemon::spawn(seed).await.unwrap();
        let run = create_run(&daemon, name).await;
        Bench { daemon, gates, run }
    }

    /// `node` ends its lap `lap` on `verdict`, now or once it gets there.
    fn say(&self, node: &str, lap: i64, verdict: &str) {
        let dir = self.gates.path().join(&self.run);
        std::fs::create_dir_all(&dir).unwrap();
        let written = dir.join("next");
        std::fs::write(&written, verdict).unwrap();
        std::fs::rename(written, dir.join(format!("{node}-{lap}"))).unwrap();
    }

    async fn command(&self, body: Value) {
        let path = format!("/runs/{}/commands", self.run);
        let (status, answer) = post_json(&self.daemon, &path, body.clone()).await;
        assert_eq!(status, 200, "{body}: {answer}");
    }

    /// `node` runs its lap `lap`.
    async fn runs(&self, node: &str, lap: i64) {
        wait_run(
            &self.daemon,
            &self.run,
            &format!("{node}#{lap} runs"),
            |r| r["nodes"][node]["status"] == "running" && r["nodes"][node]["iter"] == lap,
        )
        .await;
    }

    /// Every event of the Run is ten minutes old.
    async fn age(&self) {
        let db = self.daemon.repo_root().join(".pdo").join("pdo.db");
        let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", db.display()))
            .await
            .unwrap();
        let then = (chrono::Utc::now() - chrono::Duration::minutes(10))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        sqlx::query("UPDATE events SET ts = ? WHERE run_id = ?")
            .bind(&then)
            .bind(&self.run)
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
    }

    /// The reason of the wait the sweeps put the Run in, once it was silent.
    async fn waits_because(&self) -> String {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            self.age().await;
            self.daemon.run_stale_detection_tick().await;
            let run = self.daemon.get_json(&format!("/runs/{}", self.run)).await;
            if run["status"] == "awaiting_user" {
                assert_eq!(run["awaiting_reason_code"], "run_stalled", "{run:#}");
                let reason = run["awaiting_reason"].as_str().unwrap();
                let cause =
                    reason.strip_prefix("run_stalled: nothing is running and nothing can start: ");
                return cause.unwrap_or_else(|| panic!("{reason}")).to_string();
            }
            assert!(Instant::now() < deadline, "still silent: {run:#}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
}

#[tokio::test]
async fn a_loop_whose_edge_back_has_no_condition_says_what_it_waits_for() {
    let edges = [
        "start -> build",
        "build -> check",
        "check -> build",
        "check -> end PASS",
    ];
    let bench = Bench::launch("nowhen", &["build", "check"], &edges, "build, check").await;
    assert_eq!(
        bench.waits_because().await,
        "`build` never started: it waits for `check`, which runs after it \
         (the edge back `check -> build` has no condition)"
    );
}

/// The route replaces the edges of `a`: nobody waits for `b`, which `a` would have
/// started.
#[tokio::test]
async fn a_route_forced_on_a_node_at_work_ends_the_run_without_the_node_it_left_out() {
    let edges = [
        "start -> a",
        "a -> b PASS",
        "a -> c FAIL",
        "b -> end",
        "c -> end",
    ];
    let bench = Bench::launch("forced", &["a", "b", "c"], &edges, "").await;
    bench.runs("a", 1).await;
    bench
        .command(json!({ "kind": "force_route", "from": "a", "target": "c" }))
        .await;
    bench.say("a", 1, "PASS");
    bench.say("c", 1, "PASS");
    let run = wait_run_status(&bench.daemon, &bench.run, "completed").await;
    assert_eq!(run["nodes"]["c"]["status"], "completed");
    assert_eq!(run["nodes"]["b"]["status"], "skipped");
}

/// At once: no sweep runs, and the last event is seconds old.
#[tokio::test]
async fn a_loop_whose_only_way_on_is_not_chosen_waits_for_its_user_at_once() {
    let edges = [
        "start -> pick",
        "pick -> build PASS",
        "build -> pick FAIL",
        "build -> end PASS",
    ];
    let bench = Bench::launch("pick", &["pick", "build"], &edges, "pick, build").await;
    bench.say("pick", 1, "PASS");
    bench.say("build", 1, "FAIL");
    bench.say("pick", 2, "FAIL");
    let run = wait_run_status(&bench.daemon, &bench.run, "awaiting_user").await;
    assert_eq!(run["awaiting_reason_code"], "unrouted", "{run:#}");
    let reason = run["awaiting_reason"].as_str().unwrap();
    assert!(reason.contains("node 'pick' (iter 2)"), "{reason}");
    assert!(reason.contains("not fired (read verdict=FAIL)"), "{reason}");
}

/// The Retry replays `build` at its lap 1, then the join runs the lap in progress.
#[tokio::test]
async fn a_retry_of_a_node_the_last_lap_skipped_goes_on_at_the_lap_in_progress() {
    let edges = [
        "start -> pick",
        "pick -> build PASS",
        "pick -> check",
        "build -> after",
        "after -> check",
        "check -> pick FAIL",
        "check -> end PASS",
    ];
    let nodes = ["pick", "build", "after", "check"];
    let bench = Bench::launch("behind", &nodes, &edges, "pick, build, after, check").await;
    for (node, lap, verdict) in [
        ("pick", 1, "PASS"),
        ("build", 1, "PASS"),
        ("after", 1, "PASS"),
        ("check", 1, "FAIL"),
        ("pick", 2, "FAIL"),
        ("check", 2, "PASS"),
    ] {
        bench.say(node, lap, verdict);
    }
    wait_run_status(&bench.daemon, &bench.run, "completed").await;

    // `pipeline.yaml` and the scripts of the four nodes, each announced once read: one
    // that came as `build` ends would start `after` at the lap in progress.
    wait_creation_announced(&bench.daemon, &bench.run, 5).await;
    let retry = format!("/runs/{}/nodes/build/retry", bench.run);
    let (status, answer) = post_json(&bench.daemon, &retry, json!({})).await;
    assert_eq!(status, 200, "{answer}");
    let run = wait_run(&bench.daemon, &bench.run, "completed again", |r| {
        r["sessions_spawned"] == 9 && r["status"] == "completed"
    })
    .await;
    assert_eq!(run["nodes"]["build"]["iter"], 1);
    assert_eq!(run["nodes"]["check"]["iter"], 2);
}

/// The Run cancelled in lap 2 goes on at lap 2, and ends.
#[tokio::test]
async fn a_run_cancelled_in_lap_2_then_reopened_goes_on_at_lap_2() {
    let edges = [
        "start -> build",
        "build -> check",
        "check -> build FAIL",
        "check -> end PASS",
    ];
    let bench = Bench::launch("again", &["build", "check"], &edges, "build, check").await;
    bench.say("build", 1, "PASS");
    bench.say("check", 1, "FAIL");
    bench.runs("build", 2).await;
    bench.command(json!({ "kind": "cancel_run" })).await;
    wait_node_status(&bench.daemon, &bench.run, "build", "stopped").await;
    bench.command(json!({ "kind": "reopen_run" })).await;
    bench.runs("build", 2).await;

    bench.say("build", 2, "PASS");
    bench.say("check", 2, "PASS");
    wait_run_status(&bench.daemon, &bench.run, "completed").await;
}

/// `build` requires what `pick` gives it at lap 1 and not at lap 2, where `check`
/// goes on without it. Its Retry replays lap 2, on the files of lap 1 untouched.
#[tokio::test]
async fn a_node_without_its_required_input_at_lap_2_is_skipped_there_and_retried_there() {
    let edges = [
        "start -> pick",
        "pick -> build PASS",
        "pick -> side",
        "side -> build",
        "build -> check",
        "side -> check",
        "check -> pick FAIL",
        "check -> end PASS",
    ];
    let nodes = ["pick", "build!pick", "side", "check"];
    let bench = Bench::launch("lap2", &nodes, &edges, "pick, build, side, check").await;
    for (node, lap, verdict) in [
        ("pick", 1, "PASS"),
        ("side", 1, "PASS"),
        ("build", 1, "PASS"),
        ("check", 1, "FAIL"),
        ("pick", 2, "FAIL"),
        ("side", 2, "PASS"),
        ("check", 2, "PASS"),
    ] {
        bench.say(node, lap, verdict);
    }
    let run = wait_run_status(&bench.daemon, &bench.run, "completed").await;
    let build = &run["nodes"]["build"];
    assert_eq!(
        (&build["status"], &build["iter"]),
        (&json!("skipped"), &json!(2))
    );
    let reason = build["skip_reason"].as_str().unwrap();
    assert!(reason.contains("required input 'from_pick'"), "{reason}");

    let retry = format!("/runs/{}/nodes/build/retry", bench.run);
    let (status, answer) = post_json(&bench.daemon, &retry, json!({})).await;
    assert_eq!(status, 200, "{answer}");
    bench.runs("build", 2).await;
    bench.say("build", 2, "PASS");
    let run = wait_run_status(&bench.daemon, &bench.run, "completed").await;
    let laps = run["nodes"]["build"]["iterations"].as_array().unwrap();
    assert_eq!(laps.last().unwrap()["status"], "completed");
}
