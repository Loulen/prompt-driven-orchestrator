//! A Run set aside whose Reprise finds no harness on its new Runner
//! (CORE-763): no session starts there, so its node is interrupted as a launch
//! would be, « Harness missing », and what the session before it asked is not
//! lost. Once the harness is there, `recover_node` resumes the conversation,
//! says which Runner it left, and declares the question again.
//!
//! The Runners run no command override (it skips the probe of the binary): the
//! `claude` on their `PATH` is a script of the test, taken away then put back.

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::provided_runner::{agent_fixture_with, create_run, run_state, runner_worktree, Fixture};
use crate::provided_runner::{events, wait_node};
use crate::provided_runner_resume_point::{
    asks_with_its_resume_point, holds_a_conversation, post, RUNNER_B,
};
use crate::provided_runner_set_aside::{first_message, is_set_aside, resumed};
use crate::test_extension::runners::{RUNNER, RUNNER_NAME};

/// Asks once the test says so (`ASK`); resumed, it sits.
const FAKE_CLAUDE: &str = "#!/bin/sh\n\
     if [ ! -f untracked.txt ]; then\n\
     echo 'work in progress' > untracked.txt\n\
     while [ ! -f ASK ]; do sleep 0.05; done\n\
     pdo wait-user --message 'which colour?' --option blue --option green --multi\n\
     fi\n\
     exec sleep 600\n";

struct Machine {
    f: Fixture,
    claude: PathBuf,
}

impl Machine {
    fn install_claude(&self) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(self.claude.parent().unwrap()).unwrap();
        std::fs::write(&self.claude, FAKE_CLAUDE).unwrap();
        std::fs::set_permissions(&self.claude, PermissionsExt::from_mode(0o755)).unwrap();
    }

    /// `w` waits on [`RUNNER`]; its Run set aside, then resumed on `to`, where
    /// `claude` is gone, by `answer` or without one. The Run once its Reprise is
    /// done.
    async fn resumed_without_claude(to: &str, answer: Option<&str>) -> (Self, String, Value) {
        let to = to.to_string();
        let mut bin = PathBuf::new();
        let f = agent_fixture_with(|setup| {
            bin = setup.home.with_file_name("runner-bin");
            // Probed there, and the `PATH` of its sessions.
            let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
            setup.env = vec![("PDO_HARNESS_PROBE_PATH".into(), path)];
            setup.completion_wait_ms = 1_500;
            setup.resume_to = Some(to);
        })
        .await;
        let claude = bin.join("claude");
        let machine = Self { f, claude };
        machine.install_claude();
        let f = &machine.f;
        let run_id = create_run(&f.daemon).await;
        wait_node(&f.daemon, &run_id, "w", "running").await;
        let clone = runner_worktree(&f.daemon, &run_id).await;
        holds_a_conversation(f, &run_id, &clone).await;
        asks_with_its_resume_point(f, &run_id, &clone).await;
        is_set_aside(f, &run_id).await;

        std::fs::remove_file(&machine.claude).unwrap();
        let (path, body) = match answer {
            Some(text) => ("nodes/w/reply", json!({ "text": text })),
            None => ("commands", json!({ "kind": "resume_run" })),
        };
        post(&f.daemon, &format!("/runs/{run_id}/{path}"), body).await;
        let run = resumed(f, &run_id).await;
        (machine, run_id, run)
    }

    /// `recover_node` of `w`: its status and what it answers.
    async fn recover(&self, run_id: &str) -> (u16, Value) {
        let resp = reqwest::Client::new()
            .post(format!("{}/runs/{run_id}/commands", self.f.daemon.url()))
            .json(&json!({ "kind": "recover_node", "node_id": "w", "iter": 1 }))
            .send()
            .await
            .unwrap();
        (resp.status().as_u16(), resp.json().await.unwrap())
    }
}

/// `w` says its harness is missing on `to`, then, once it is there, waits for
/// the same answer. What its agent read first.
async fn its_question_outlives_the_missing_harness(to: &str) -> String {
    let (machine, run_id, run) = Machine::resumed_without_claude(to, None).await;
    let f = &machine.f;
    let says_missing = |run: &Value| {
        assert_eq!(run["runner"], to, "{run:#}");
        assert_eq!(run["nodes"]["w"]["status"], "interrupted", "{run:#}");
        let reason = run["nodes"]["w"]["failure_reason"].as_str().unwrap_or("");
        assert!(reason.starts_with("harness_binary_missing: "), "{run:#}");
        assert!(reason.contains("`claude` not found on Runner"), "{reason}");
    };
    says_missing(&run);
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;

    // Reopened too early: refused, for the same cause.
    let (status, body) = machine.recover(&run_id).await;
    assert_eq!(
        (status, &body["error"]),
        (409, &json!("harness_binary_missing")),
        "{body}"
    );
    says_missing(&run_state(&f.daemon, &run_id).await);

    machine.install_claude();
    let (status, body) = machine.recover(&run_id).await;
    let log = events(&f.daemon, &run_id).await;
    assert_eq!(
        (status, &body["mechanism"]),
        (200, &json!("reattach")),
        "{body}\n{log:#?}"
    );
    assert_eq!(f.daemon.pinned_session_id(&run_id, "w").await, sid);
    let run = wait_node(&f.daemon, &run_id, "w", "awaiting_user").await;
    let wait = &run["nodes"]["w"]["awaiting"];
    assert_eq!(wait["cause"], "declared", "{run:#}");
    assert_eq!(wait["message"], "which colour?", "{run:#}");
    assert_eq!(wait["options"], json!(["blue", "green"]), "{run:#}");
    assert_eq!(wait["multi"], true, "{run:#}");
    let first = first_message(f, &run_id).await;
    assert!(first.contains("nobody answered yet"), "{first}");
    assert!(!first.contains("carry on"), "{first}");
    first
}

#[tokio::test]
async fn on_another_runner_it_still_asks_and_is_told_that_it_moved() {
    let first = its_question_outlives_the_missing_harness(RUNNER_B).await;
    assert!(
        first.contains(&format!("Runner `{RUNNER_NAME}`")),
        "{first}"
    );
    assert!(first.contains(&format!("Runner `{RUNNER_B}`")), "{first}");
}

#[tokio::test]
async fn back_on_the_runner_it_left_it_still_asks() {
    let first = its_question_outlives_the_missing_harness(RUNNER).await;
    assert!(first.contains("in place"), "{first}");
}

/// The answer that asked for the Reprise is lost with it: the node says so for
/// as long as its session is not back, whatever « Reopen » is refused for.
#[tokio::test]
async fn an_answer_not_delivered_is_told_until_the_session_is_back() {
    let (machine, run_id, run) = Machine::resumed_without_claude(RUNNER_B, Some("blue")).await;
    let f = &machine.f;
    let says_lost = |run: &Value| {
        let reason = run["nodes"]["w"]["failure_reason"].as_str().unwrap_or("");
        assert!(reason.starts_with("harness_binary_missing: "), "{run:#}");
        let told = "answer it again: the answer kept for it was not delivered";
        assert_eq!(reason.matches(told).count(), 1, "{reason}");
    };
    says_lost(&run);
    for _ in 0..2 {
        let (status, body) = machine.recover(&run_id).await;
        assert_eq!(status, 409, "{body}");
        says_lost(&run_state(&f.daemon, &run_id).await);
    }

    machine.install_claude();
    let (status, body) = machine.recover(&run_id).await;
    assert_eq!(status, 200, "{body}");
    let run = wait_node(&f.daemon, &run_id, "w", "awaiting_user").await;
    assert_eq!(run["nodes"]["w"]["awaiting"]["message"], "which colour?");
}
