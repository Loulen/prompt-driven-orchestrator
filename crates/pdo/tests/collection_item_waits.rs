//! CORE-676, against a real daemon: the question of one item of a collection.
//! Each item has its own agent, all at work at the same time; whichever asks,
//! its node and its Run wait for the user on it as long as it is not answered,
//! whatever the others do. The first that asked is told, with how many others
//! wait.

use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use crate::collection_lap_death::{laps, three, Fanout};
use crate::common::flow::{self, wait_run};
use crate::common::{ensure_pdo_on_path, TestDaemon};

impl Fanout {
    async fn post(&self, route: &str, body: Value) -> (u16, Value) {
        let path = format!("/runs/{}/nodes/item/{route}", self.run_id);
        let (status, body) = flow::post_json(&self.daemon, &path, body).await;
        (status.into(), body)
    }

    /// `pdo wait-user --message <message>` from item `iter`.
    async fn asks(&self, iter: i64, message: &str) {
        let wait = json!({ "iter": iter, "message": message });
        let (status, body) = self.post("wait-user", wait).await;
        assert_eq!(status, 200, "item {iter} asks: {body}");
    }

    async fn answered(&self, iter: i64) {
        let (status, body) = self.post("wait-user/lift", json!({ "iter": iter })).await;
        assert_eq!(status, 200, "item {iter} is answered: {body}");
    }

    /// The node and its Run wait on item `item`, `others` more waiting; the Run
    /// says `reason`.
    async fn assert_waits_on(&self, item: i64, others: Option<i64>, reason: &str) {
        let run = self.run().await;
        assert_eq!(run["status"], "awaiting_user", "{run:#}");
        assert_eq!(run["awaiting_reason"], reason, "{run:#}");
        let node = &run["nodes"]["item"];
        assert_eq!(node["status"], "awaiting_user", "{run:#}");
        // The iteration its panel opens on.
        assert_eq!(node["iter"], item, "{run:#}");
        assert_eq!(node["awaiting"]["item"], item, "{run:#}");
        let told = node["awaiting"]["others_waiting"].as_i64();
        assert_eq!(told, others, "{run:#}");
    }
}

#[tokio::test]
async fn the_question_of_the_first_item_is_told_until_it_is_answered() {
    let f = Fanout::three().await;
    f.asks(1, "Which colour?").await;
    let alone = "Item 1 asks: Which colour?";
    f.assert_waits_on(1, None, alone).await;

    f.asks(2, "Which size?").await;
    f.finish(3).await;
    f.sweep().await;
    let both = "Item 1 asks: Which colour? · 1 more item waits";
    f.assert_waits_on(1, Some(1), both).await;

    // Asked again, the first keeps its place.
    f.asks(1, "Red or blue?").await;
    let again = "Item 1 asks: Red or blue? · 1 more item waits";
    f.assert_waits_on(1, Some(1), again).await;

    f.answered(1).await;
    f.assert_waits_on(2, None, "Item 2 asks: Which size?").await;
    f.answered(2).await;
    let run = f.run().await;
    assert_eq!(run["status"], "running", "{run:#}");
    assert_eq!(run["nodes"]["item"]["status"], "running", "{run:#}");

    f.finish(1).await;
    let run = f.run().await;
    let node = &run["nodes"]["item"];
    assert_eq!(
        node["status"], "running",
        "item 2 is still at work: {run:#}"
    );
    f.finish(2).await;
    f.assert_completes().await;
}

/// The item that asks ends without an answer: nothing is left to wait for.
#[tokio::test]
async fn the_wait_of_an_item_ends_with_it() {
    let f = Fanout::three().await;
    f.asks(2, "Which size?").await;
    f.finish(2).await;
    let run = f.run().await;
    assert_eq!(run["status"], "running", "{run:#}");
    f.finish(1).await;
    f.finish(3).await;
    f.assert_completes().await;
}

/// Each item shows the dialog « trust this folder », waits for its own answer
/// (`answer-<item>` in `answers`), then works until it is told done.
fn agent_asked_to_trust(answers: &Path) -> String {
    let screen = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../pdo-harness/tests/fixtures/dialogs/claude-2.1.333-quick-safety-check.txt"
    );
    format!(
        "cat '{screen}'; \
         while [ ! -f {}/answer-$PDO_NODE_ITER ]; do sleep 0.05; done; \
         for i in $(seq 1 60); do echo \"working $i\"; done; exec sleep 600",
        answers.display()
    )
}

/// The watch of an item's dialog went away as soon as another item started.
#[tokio::test]
async fn each_item_asked_to_trust_the_folder_waits_for_its_own_answer() {
    ensure_pdo_on_path();
    let answers = tempfile::tempdir().unwrap();
    let agent = agent_asked_to_trust(answers.path());
    let daemon = TestDaemon::spawn_with_override(three, Some(agent))
        .await
        .unwrap();
    let f = Fanout::of(daemon, 3).await;
    let answer = |iter: i64| {
        std::fs::write(answers.path().join(format!("answer-{iter}")), "1").unwrap();
    };
    let statuses = |expected: [&str; 3]| {
        let expected: Vec<(i64, String)> = (1..).zip(expected.map(String::from)).collect();
        let (daemon, run_id) = (&f.daemon, &f.run_id);
        async move {
            let what = format!("items at {expected:?}");
            wait_run(daemon, run_id, &what, |run| laps(run) == expected).await
        }
    };

    let run = statuses(["awaiting_user"; 3]).await;
    let wait = &run["nodes"]["item"]["awaiting"];
    assert_eq!(wait["cause"], "harness_dialog", "{run:#}");
    assert_eq!(wait["others_waiting"], 2, "{run:#}");
    let first = wait["item"].as_i64().unwrap();
    let reason = run["awaiting_reason"].as_str().unwrap();
    assert!(
        reason.starts_with(&format!("item, item {first}: ")),
        "{reason}"
    );
    assert!(reason.ends_with(" · 2 more items wait"), "{reason}");

    answer(2);
    statuses(["awaiting_user", "running", "awaiting_user"]).await;
    answer(3);
    let run = statuses(["awaiting_user", "running", "running"]).await;
    assert_eq!(run["nodes"]["item"]["awaiting"]["item"], 1, "{run:#}");
    f.finish(3).await;
    // Longer than two readings of the terminals.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let run = f.run().await;
    assert_eq!(run["nodes"]["item"]["status"], "awaiting_user", "{run:#}");
    answer(1);
    statuses(["running", "running", "completed"]).await;
    f.finish(1).await;
    f.finish(2).await;
    f.assert_completes().await;
}
