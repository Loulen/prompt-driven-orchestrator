//! Layer 3a — the death of one agent of a collection, against a real daemon:
//! each item has its own agent, all at work at the same time. Whichever dies,
//! it is told interrupted and the Run waits for its user until it is
//! relaunched, whatever the other items do meanwhile (ADR-0049). An item that
//! ended is never started again.

use std::time::Duration;

use crate::cli_operator::pdo;
use crate::common::flow::{self, wait_run, wait_run_status};
use crate::common::{ensure_pdo_on_path, lock_session_cap, TestDaemon};

/// `start → planner → item → end`, `item` an agent run once per topic.
const FANOUT: &str = r#"name: fanout
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: planner, name: planner, type: script, outputs: [{ name: plan }] }
  - { id: item, name: item, type: agent, isolated_worktree: false, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: planner, port: task }
  - source: { node: planner, port: plan }
    target: { node: item, port: plan }
  - source: { node: item, port: out }
    target: { node: end, port: result }
loops:
  - { id: topics_fanout, kind: collection, over: topics, members: [item] }
"#;

fn seed(repo: &std::path::Path, topics: &str) -> anyhow::Result<()> {
    flow::write_pipeline(repo, "fanout", FANOUT)?;
    let prompts = repo.join(".pdo/pipelines/fanout.prompts");
    std::fs::write(prompts.join("item.md"), "Do the item.\n")?;
    std::fs::write(
        prompts.join("planner.md"),
        format!(
            "#!/usr/bin/env bash\nset -euo pipefail\n\
             printf -- '---\\ntopics: [{topics}]\\n---\\nplan\\n' > \"$PDO_OUTPUT_PLAN\"\n"
        ),
    )?;
    flow::git_init(repo)
}

fn two(repo: &std::path::Path) -> anyhow::Result<()> {
    seed(repo, "alpha, beta")
}

fn two_and_solo(repo: &std::path::Path) -> anyhow::Result<()> {
    flow::write_pipeline(repo, "solo", &flow::solo_pipeline_yaml("solo", false))?;
    two(repo)
}

pub(crate) fn three(repo: &std::path::Path) -> anyhow::Result<()> {
    seed(repo, "alpha, beta, gamma")
}

/// A Run whose `item` works on `items` topics at once.
pub(crate) struct Fanout {
    pub(crate) daemon: TestDaemon,
    pub(crate) run_id: String,
}

impl Fanout {
    pub(crate) async fn of(daemon: TestDaemon, items: i64) -> Self {
        let run_id = flow::create_run(&daemon, "fanout").await;
        let fanout = Self { daemon, run_id };
        for iter in 1..=items {
            fanout.wait_at_work(iter, 1).await;
        }
        fanout
    }

    async fn two() -> Self {
        ensure_pdo_on_path();
        Self::of(TestDaemon::spawn(two).await.unwrap(), 2).await
    }

    pub(crate) async fn three() -> Self {
        ensure_pdo_on_path();
        Self::of(TestDaemon::spawn(three).await.unwrap(), 3).await
    }

    pub(crate) async fn run(&self) -> serde_json::Value {
        self.daemon
            .get_json(&format!("/runs/{}", self.run_id))
            .await
    }

    /// How many events `kind` the lap `iter` of `item` has.
    async fn count(&self, kind: &str, iter: i64) -> usize {
        let path = format!("/runs/{}/events", self.run_id);
        let events = self.daemon.get_json(&path).await;
        let of_lap = |e: &&serde_json::Value| {
            e["kind"] == kind && e["node_id"] == "item" && e["iter"] == iter
        };
        events.as_array().unwrap().iter().filter(of_lap).count()
    }

    /// Wait until lap `iter` was started `starts` times and its session is up.
    async fn wait_at_work(&self, iter: i64, starts: usize) {
        let session = flow::session_name(&self.run_id, "item", iter);
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while self.count("node_started", iter).await < starts
            || !flow::tmux_session_exists(&self.daemon, &session)
        {
            assert!(
                std::time::Instant::now() < deadline,
                "item {iter} never got its session: {}",
                self.run().await
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Kill the session of lap `iter` under the daemon.
    pub(crate) fn kill(&self, iter: i64) {
        let session = flow::session_name(&self.run_id, "item", iter);
        let killed = std::process::Command::new("tmux")
            .args(["-L", &self.daemon.tmux_socket(), "kill-session", "-t"])
            .arg(format!("={session}"))
            .status()
            .unwrap();
        assert!(killed.success(), "kill-session {session}");
    }

    pub(crate) async fn sweep(&self) {
        self.daemon.run_stale_detection_tick().await;
    }

    /// Lap `iter` ends its work, as `pdo complete` does.
    pub(crate) async fn finish(&self, iter: i64) {
        flow::write_out_artifact_at(&self.daemon, &self.run_id, "item", iter);
        let (status, body) = flow::post_json(
            &self.daemon,
            &format!("/runs/{}/nodes/item/done", self.run_id),
            serde_json::json!({ "iter": iter }),
        )
        .await;
        assert_eq!(status, 200, "item {iter} completes: {body}");
        wait_run(&self.daemon, &self.run_id, "the item is done", |run| {
            laps(run).contains(&(iter, "completed".into()))
        })
        .await;
    }

    pub(crate) async fn command(&self, command: serde_json::Value) -> serde_json::Value {
        let path = format!("/runs/{}/commands", self.run_id);
        let (status, body) = flow::post_json(&self.daemon, &path, command.clone()).await;
        assert_eq!(status, 200, "{command}: {body}");
        body
    }

    async fn recover(&self, iter: i64) {
        self.command(serde_json::json!({
            "kind": "recover_node", "node_id": "item", "iter": iter,
        }))
        .await;
    }

    /// The Run waits for its user because of the death of lap `dead`, and its
    /// laps read `expected`.
    async fn assert_waits_for(&self, dead: i64, expected: &[&str]) {
        let run = self.run().await;
        assert_eq!(run["status"], "awaiting_user", "{run:#}");
        assert_eq!(run["awaiting_reason_code"], "session_died", "{run:#}");
        let reason = run["awaiting_reason"].as_str().unwrap_or_default();
        assert!(
            reason.contains(&format!("-item-iter-{dead} ")),
            "the reason names item {dead}: {reason}"
        );
        assert_eq!(run["nodes"]["item"]["status"], "interrupted", "{run:#}");
        let expected: Vec<(i64, String)> =
            (1..).zip(expected.iter().map(|s| s.to_string())).collect();
        assert_eq!(laps(&run), expected, "{run:#}");
    }

    pub(crate) async fn assert_completes(&self) {
        let run = wait_run_status(&self.daemon, &self.run_id, "completed").await;
        assert_eq!(run["nodes"]["item"]["status"], "completed", "{run:#}");
    }
}

/// Each lap of `item`, with its status.
pub(crate) fn laps(run: &serde_json::Value) -> Vec<(i64, String)> {
    let laps = run["nodes"]["item"]["iterations"].as_array();
    laps.into_iter()
        .flatten()
        .map(|lap| {
            let status = lap["status"].as_str().unwrap_or_default().to_string();
            (lap["iter"].as_i64().unwrap_or_default(), status)
        })
        .collect()
}

#[tokio::test]
async fn an_item_dying_while_another_works_is_told_and_the_run_keeps_waiting() {
    let f = Fanout::two().await;
    f.kill(1);
    f.sweep().await;
    f.assert_waits_for(1, &["interrupted", "running"]).await;

    f.finish(2).await;
    f.sweep().await;
    f.assert_waits_for(1, &["interrupted", "completed"]).await;
}

#[tokio::test]
async fn an_item_dying_after_the_last_one_ended_is_told() {
    let f = Fanout::two().await;
    f.finish(2).await;
    f.kill(1);
    f.sweep().await;
    f.assert_waits_for(1, &["interrupted", "completed"]).await;
}

#[tokio::test]
async fn the_death_of_the_middle_item_interrupts_it_alone() {
    let f = Fanout::three().await;
    f.kill(2);
    f.sweep().await;
    f.assert_waits_for(2, &["running", "interrupted", "running"])
        .await;
    f.finish(1).await;
    f.finish(3).await;
    f.sweep().await;
    f.assert_waits_for(2, &["completed", "interrupted", "completed"])
        .await;
}

/// The death of the last item was told, then erased by the next completion.
#[tokio::test]
async fn the_death_of_the_last_item_outlives_the_end_of_the_others() {
    let f = Fanout::two().await;
    f.kill(2);
    f.sweep().await;
    f.assert_waits_for(2, &["running", "interrupted"]).await;
    f.finish(1).await;
    f.sweep().await;
    f.assert_waits_for(2, &["completed", "interrupted"]).await;
}

/// No liveness sweep runs on a nested daemon: the start alone tells it.
#[tokio::test]
async fn an_item_found_dead_when_the_daemon_starts_is_told() {
    ensure_pdo_on_path();
    let f = Fanout::of(TestDaemon::spawn_nested(two).await.unwrap(), 2).await;
    f.kill(1);
    f.finish(2).await;
    assert_eq!(f.count("node_interrupted", 1).await, 0);
    f.daemon.run_boot_recovery_tick().await;
    f.assert_waits_for(1, &["interrupted", "completed"]).await;
}

#[tokio::test]
async fn the_run_waits_until_the_last_dead_item_is_recovered() {
    let f = Fanout::three().await;
    f.kill(1);
    f.kill(2);
    f.sweep().await;
    f.finish(3).await;
    f.assert_waits_for(1, &["interrupted", "interrupted", "completed"])
        .await;

    f.recover(1).await;
    f.wait_at_work(1, 2).await;
    f.assert_waits_for(2, &["running", "interrupted", "completed"])
        .await;
    f.finish(1).await;
    f.sweep().await;
    f.assert_waits_for(2, &["completed", "interrupted", "completed"])
        .await;

    f.recover(2).await;
    f.wait_at_work(2, 2).await;
    let run = f.run().await;
    assert_eq!(run["status"], "running", "nothing is dead: {run:#}");
    f.finish(2).await;
    f.assert_completes().await;
    assert_eq!(f.count("node_started", 1).await, 2);
    assert_eq!(f.count("node_started", 3).await, 1, "a done item runs once");
}

/// `pdo node recover` without `--iter` started the item its node speaks for
/// again, at work, and left the dead one.
#[tokio::test]
async fn the_cli_recovers_the_dead_item_without_naming_it() {
    let f = Fanout::three().await;
    f.kill(2);
    f.sweep().await;
    pdo(&f.daemon, &["node", "recover", &f.run_id, "item"])
        .await
        .ok();
    f.wait_at_work(2, 2).await;
    let run = f.run().await;
    assert_eq!(run["status"], "running", "nothing is dead: {run:#}");
    for iter in [1, 3] {
        assert_eq!(f.count("node_started", iter).await, 1, "item {iter}");
        f.finish(iter).await;
    }
    f.finish(2).await;
    f.assert_completes().await;
}

/// The relaunch of the last item answers while an earlier one is still dead:
/// its new session is its own, not one to stop.
#[tokio::test]
async fn the_last_item_recovered_first_keeps_its_session() {
    let f = Fanout::two().await;
    f.kill(1);
    f.kill(2);
    f.sweep().await;
    f.recover(2).await;
    f.wait_at_work(2, 2).await;
    f.sweep().await;
    f.assert_waits_for(1, &["interrupted", "running"]).await;
    f.recover(1).await;
    f.wait_at_work(1, 2).await;
    f.finish(1).await;
    f.finish(2).await;
    f.assert_completes().await;
}

#[tokio::test]
async fn reopening_the_run_starts_every_dead_item_at_its_own_lap() {
    let f = Fanout::three().await;
    f.kill(1);
    f.kill(3);
    f.sweep().await;
    f.finish(2).await;

    let body = f.command(serde_json::json!({ "kind": "reopen_run" })).await;
    assert_eq!(
        body["spawned"],
        serde_json::json!([
            { "node_id": "item", "iter": 1 },
            { "node_id": "item", "iter": 3 },
        ]),
        "{body}"
    );
    f.wait_at_work(1, 2).await;
    f.wait_at_work(3, 2).await;
    f.finish(1).await;
    f.finish(3).await;
    f.assert_completes().await;
    assert_eq!(f.count("node_started", 2).await, 1, "a done item runs once");
}

#[tokio::test]
async fn an_item_relaunched_behind_a_completed_one_is_told_when_it_dies_again() {
    let f = Fanout::two().await;
    f.finish(2).await;
    f.kill(1);
    f.sweep().await;
    f.recover(1).await;
    f.wait_at_work(1, 2).await;

    f.kill(1);
    f.sweep().await;
    f.assert_waits_for(1, &["interrupted", "completed"]).await;
    assert_eq!(f.count("node_interrupted", 1).await, 2);
}

#[tokio::test]
async fn a_dead_item_is_told_once() {
    let f = Fanout::two().await;
    f.kill(1);
    for _ in 0..3 {
        f.sweep().await;
    }
    f.daemon.run_boot_recovery_tick().await;
    assert_eq!(f.count("node_interrupted", 1).await, 1);
    assert_eq!(f.count("node_interrupted", 2).await, 0);
}

#[tokio::test]
async fn items_at_work_are_left_alone() {
    let f = Fanout::two().await;
    f.sweep().await;
    f.finish(2).await;
    f.sweep().await;
    let run = f.run().await;
    assert_eq!(run["status"], "running", "{run:#}");
    f.finish(1).await;
    f.assert_completes().await;
    for iter in [1, 2] {
        assert_eq!(f.count("node_interrupted", iter).await, 0);
        assert_eq!(f.count("node_started", iter).await, 1);
    }
}

/// The node reads `interrupted` for a dead item: another one still launches its
/// child Runs, is held by them, and completes itself once they end.
#[tokio::test]
async fn an_item_at_work_beside_a_dead_one_keeps_its_child_runs() {
    let f = Fanout::two().await;
    f.kill(1);
    f.sweep().await;
    f.assert_waits_for(1, &["interrupted", "running"]).await;
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", f.daemon.url()))
        .header("X-PDO-Session-Run-Id", &f.run_id)
        .header("X-PDO-Session-Node-Id", "item")
        .json(&serde_json::json!({
            "pipeline": "fanout", "input": "go", "target_repo": f.daemon.target_repo(),
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201, "the claim of item 2 is accepted");
    let child: serde_json::Value = resp.json().await.unwrap();
    let child = child["run_id"].as_str().unwrap().to_string();

    flow::write_out_artifact_at(&f.daemon, &f.run_id, "item", 2);
    let (status, body) = flow::post_json(
        &f.daemon,
        &format!("/runs/{}/nodes/item/done", f.run_id),
        serde_json::json!({ "iter": 2 }),
    )
    .await;
    assert_ne!(status, 200, "held by its child: {body}");

    let (status, body) = flow::post_json(
        &f.daemon,
        &format!("/runs/{child}/commands"),
        serde_json::json!({ "kind": "cancel_run" }),
    )
    .await;
    assert_eq!(status, 200, "cancel_run: {body}");
    wait_run(&f.daemon, &f.run_id, "item 2 completes itself", |run| {
        laps(run).contains(&(2, "completed".into()))
    })
    .await;
    f.assert_waits_for(1, &["interrupted", "completed"]).await;
}

/// At the session cap, the dead item started again waits for its slot at its
/// own lap, then starts there once a slot frees.
#[tokio::test]
async fn a_dead_item_reopened_at_the_session_cap_starts_once_a_slot_frees() {
    let _cap = lock_session_cap("2");
    ensure_pdo_on_path();
    let f = Fanout::of(TestDaemon::spawn(two_and_solo).await.unwrap(), 2).await;
    f.finish(2).await;
    f.kill(1);
    f.sweep().await;
    let mut others = Vec::new();
    for _ in 0..2 {
        let other = flow::create_run(&f.daemon, "solo").await;
        flow::wait_node_status(&f.daemon, &other, "worker", "running").await;
        others.push(other);
    }

    f.command(serde_json::json!({ "kind": "reopen_run" })).await;
    let run = f.run().await;
    assert_eq!(run["nodes"]["item"]["status"], "waiting", "{run:#}");
    assert_eq!(run["nodes"]["item"]["iter"], 1, "{run:#}");
    f.sweep().await;
    assert_eq!(f.count("node_interrupted", 1).await, 1);

    let (status, body) = flow::complete_node(&f.daemon, &others[0], "worker").await;
    assert_eq!(status, 200, "a slot frees: {body}");
    f.wait_at_work(1, 2).await;
    f.finish(1).await;
    f.assert_completes().await;
}
