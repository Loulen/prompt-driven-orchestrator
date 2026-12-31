//! A node requests a Secret confié (CONTEXT.md, `pdo secret request`),
//! through the real binary against a real daemon, dummy values only.
//!
//! - Its Run waits for a person, who gives the secret in the node's panel or
//!   on the command line, or refuses it: the node resumes, its agent told,
//!   never the value. Any other answer closes the request too.
//! - One the Run has already is answered at once.
//! - The request survives the Run set aside: the secret given or refused
//!   resumes it, its agent told as it resumes.

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::cli_operator::pdo;
use crate::common::flow::{create_run, wait_node_status};
use crate::common::TestDaemon;
use crate::embedded_runner_launch::interrupted_with_a_conversation;
use crate::provided_runner::{
    agent_fixture_with, create_run as create_provided, events, run_state, runner_worktree,
    wait_node, Fixture,
};
use crate::provided_runner_resume_point::{
    asks_with_its_resume_point, holds_a_conversation, on_two_runners, post, RUNNER_B,
};
use crate::provided_runner_set_aside::{first_message, is_set_aside, resumed};
use crate::run_secrets::{embedded_with, give, until, VALUE};

/// The tail of a node: on `GO`, it requests the secret (what it reads goes to
/// `asked`), then, at each message it gets (`told`), tries to use it.
const ASKS: &str = "while [ ! -f GO ]; do sleep 0.05; done; \
     pdo secret request DEMO > asked 2>&1; echo $? > code; \
     pdo secret request OTHER > other 2>&1; echo $? > other-code; touch ASKED; \
     while read -r line; do echo \"$line\" >> told; \
     pdo secret exec DEMO -- sh -c 'printf %s \"$DEMO\"' > seen 2> refused; touch DONE; done";

struct Node {
    daemon: TestDaemon,
    run_id: String,
    worktree: PathBuf,
}

impl Node {
    async fn started() -> Self {
        let daemon = embedded_with(ASKS).await;
        let run_id = create_run(&daemon, "solo").await;
        wait_node_status(&daemon, &run_id, "worker", "running").await;
        let run_dir = daemon.repo_root().join(".pdo/runs").join(&run_id);
        Self {
            daemon,
            run_id,
            worktree: run_dir.join("worktree"),
        }
    }

    async fn asks(&self) {
        std::fs::write(self.worktree.join("GO"), "").unwrap();
        until(|| self.worktree.join("ASKED").exists(), "it asked").await;
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.worktree.join(file)).unwrap_or_default()
    }

    async fn run(&self) -> Value {
        run_state(&self.daemon, &self.run_id).await
    }

    /// Its agent resumed: it read a message that says `told`.
    async fn resumes(&self, told: &str) -> Value {
        wait_node_status(&self.daemon, &self.run_id, "worker", "running").await;
        until(|| self.worktree.join("DONE").exists(), "it was told").await;
        assert!(self.read("told").contains(told), "{}", self.read("told"));
        self.run().await
    }

    async fn cli(&self, args: &[&str]) -> crate::cli_operator::Out {
        let run = ["--run", self.run_id.as_str()];
        pdo(&self.daemon, &[&["secret"], args, &run].concat()).await
    }
}

async fn put(daemon: &TestDaemon, run_id: &str, value: &str) -> u16 {
    let answer = reqwest::Client::new()
        .put(format!("{}/runs/{run_id}/secrets/DEMO", daemon.url()))
        .json(&json!({ "value": value }))
        .send()
        .await
        .unwrap();
    answer.status().as_u16()
}

/// The states of what the nodes of `run` requested.
fn requests(run: &Value) -> Vec<&str> {
    let requests = run["secrets"]["requests"].as_array().unwrap();
    let states = requests.iter().map(|r| r["state"].as_str().unwrap());
    states.collect()
}

#[tokio::test]
async fn a_node_waits_for_the_secret_it_requests_then_uses_it() {
    let node = Node::started().await;
    node.asks().await;
    assert_eq!(node.read("code"), "0\n");
    let asked = node.read("asked");
    assert!(asked.contains("DEMO requested"), "{asked}");
    // One at a time.
    assert_eq!(node.read("other-code"), "3\n");
    let other = node.read("other");
    assert!(other.contains("already waits for the secret DEMO"));
    // Nor under a name that cannot be one.
    let unnamed = reqwest::Client::new()
        .post(format!(
            "{}/runs/{}/nodes/worker/secret-requests",
            node.daemon.url(),
            node.run_id
        ))
        .json(&json!({ "name": "not a name" }))
        .send()
        .await
        .unwrap();
    assert_eq!(unnamed.status(), 400);
    assert_eq!(
        unnamed.json::<Value>().await.unwrap()["error"],
        "invalid_secret"
    );

    let run = node.run().await;
    assert_eq!(run["status"], "awaiting_user", "{run:#}");
    assert_eq!(run["awaiting_reason"], "secret DEMO", "{run:#}");
    let wait = &run["nodes"]["worker"]["awaiting"];
    assert_eq!(wait["cause"], "secret_requested", "{run:#}");
    assert_eq!(wait["secret"], "DEMO", "{run:#}");
    assert_eq!(requests(&run), ["open"]);

    // An empty value is refused, and it still waits.
    assert_eq!(put(&node.daemon, &node.run_id, "  ").await, 400);
    assert_eq!(requests(&node.run().await), ["open"]);

    assert_eq!(put(&node.daemon, &node.run_id, VALUE).await, 200);
    let run = node.resumes("The secret DEMO was given to this Run").await;
    assert_eq!(node.read("seen"), VALUE, "{}", node.read("refused"));
    assert_eq!(requests(&run), ["given"]);
    let request = &run["secrets"]["requests"][0];
    assert!(request["settled_at"].is_string(), "{request}");
    let log = events(&node.daemon, &node.run_id).await;
    assert!(log.iter().any(|e| e["kind"] == "node_resumed"
        && e["payload"]["source"] == "secret_given"
        && e["payload"]["actor"].is_object()));
    let (log, run) = (format!("{log:?}"), run.to_string());
    for said in [&log, &run, &node.read("told"), &node.read("asked")] {
        assert!(!said.contains("horse"), "{said}");
    }
}

/// Its session died while it waited (CORE-563): once recovered, it is told of
/// the secret the Run got since, else it still waits for it.
async fn recovered_after_its_request(given: bool) -> (Value, String) {
    let tail = "if [ ! -f ASKED ]; then pdo secret request DEMO; touch ASKED; fi; sleep 600";
    let daemon = embedded_with(tail).await;
    let run_id = create_run(&daemon, "solo").await;
    wait_node_status(&daemon, &run_id, "worker", "awaiting_user").await;
    let worktree = daemon.repo_root().join(".pdo/runs").join(&run_id);
    let worktree = worktree.join("worktree");
    until(|| worktree.join("ASKED").exists(), "it asked").await;
    let session = pdo_session::domain::names::node_session_name(&run_id, "worker", 1);
    interrupted_with_a_conversation(&daemon, &run_id, &session).await;
    if given {
        assert_eq!(put(&daemon, &run_id, VALUE).await, 200);
    }
    let recover = json!({ "kind": "recover_node", "node_id": "worker", "iter": 1 });
    let body = post(&daemon, &format!("/runs/{run_id}/commands"), recover).await;
    assert_eq!(body["mechanism"], "reattach", "{body}");
    let first = worktree.join(".pdo/prompts/worker-iter-1.resume.md");
    (
        run_state(&daemon, &run_id).await,
        std::fs::read_to_string(first).unwrap(),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_recovered_after_its_secret_was_given_is_told_and_goes_on() {
    let (run, first) = recovered_after_its_request(true).await;
    assert!(first.contains("The secret DEMO was given"), "{first}");
    assert!(!first.contains("nobody answered"), "{first}");
    assert!(!first.contains("horse"), "{first}");
    assert_eq!(run["nodes"]["worker"]["status"], "running", "{run:#}");
    assert_eq!(requests(&run), ["given"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_recovered_before_its_secret_is_given_still_waits_for_it() {
    let (run, first) = recovered_after_its_request(false).await;
    assert!(first.contains("nobody answered yet"), "{first}");
    let wait = &run["nodes"]["worker"]["awaiting"];
    assert_eq!(wait["secret"], "DEMO", "{run:#}");
    assert_eq!(requests(&run).last(), Some(&"open"), "{run:#}");
}

#[tokio::test]
async fn the_secret_given_on_the_command_line_resumes_it_too() {
    let node = Node::started().await;
    node.asks().await;
    give(&node.daemon, &node.run_id, VALUE).await.ok();
    let run = node.resumes("The secret DEMO was given to this Run").await;
    assert_eq!(node.read("seen"), VALUE);
    assert_eq!(requests(&run), ["given"]);
}

#[tokio::test]
async fn one_the_run_has_already_is_answered_at_once() {
    let node = Node::started().await;
    give(&node.daemon, &node.run_id, VALUE).await.ok();
    node.asks().await;
    assert_eq!(node.read("code"), "0\n");
    let asked = node.read("asked");
    assert!(asked.contains("has the secret DEMO already"), "{asked}");
    let run = node.run().await;
    // `OTHER`, which it has not, is what it waits for.
    assert_eq!(run["awaiting_reason"], "secret OTHER", "{run:#}");
    assert_eq!(run["secrets"]["requests"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_request_refused_lets_the_agent_go_on_without_it() {
    let node = Node::started().await;
    node.asks().await;
    let refuse = ["refuse", "DEMO", "--node", "worker"];
    node.cli(&refuse).await.ok();
    let run = node.resumes("The secret DEMO was refused").await;
    assert_eq!(requests(&run), ["refused"]);
    let refused = node.read("refused");
    assert!(refused.contains("Continue without it"), "{refused}");

    let again = node.cli(&refuse).await;
    assert_eq!(again.code, Some(1));
    assert!(again.stderr.contains("does not wait"), "{}", again.stderr);
}

/// The agent session on a Runner: it requests the secret once told to
/// (`ASK`); started again where it worked, it tries to use the secret, then
/// keeps what it is told.
const ASKS_ON_A_RUNNER: &str = "if [ -f untracked.txt ]; then \
     pdo secret exec DEMO -- sh -c 'printf %s \"$DEMO\"' > seen 2> refused; touch DONE; \
     cat >> told; \
     else echo work > untracked.txt; while [ ! -f ASK ]; do sleep 0.05; done; \
     pdo secret request DEMO; sleep 600; fi";

/// A Run set aside while its node waits for the secret.
async fn set_aside(resume_to: Option<&str>) -> (Fixture, String) {
    let f = agent_fixture_with(|setup| {
        on_two_runners(setup);
        setup.tmux_cmd = Some(ASKS_ON_A_RUNNER.to_string());
        setup.resume_to = resume_to.map(String::from);
    })
    .await;
    let run_id = create_provided(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    holds_a_conversation(&f, &run_id, &clone).await;
    asks_with_its_resume_point(&f, &run_id, &clone).await;
    let run = is_set_aside(&f, &run_id).await;
    assert_eq!(requests(&run), ["open"], "{run:#}");
    (f, run_id)
}

/// What the resumed session wrote in `file`.
async fn wrote(f: &Fixture, run_id: &str, file: &str) -> String {
    let clone = runner_worktree(&f.daemon, run_id).await;
    until(|| clone.join("DONE").exists(), "it tried").await;
    std::fs::read_to_string(clone.join(file)).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_secret_given_to_a_run_set_aside_resumes_it_on_another_runner() {
    let (f, run_id) = set_aside(Some(RUNNER_B)).await;
    assert_eq!(put(&f.daemon, &run_id, VALUE).await, 200);
    let run = resumed(&f, &run_id).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    assert_eq!(run["nodes"]["w"]["status"], "running", "{run:#}");
    assert_eq!(requests(&run), ["given"]);
    let first = first_message(&f, &run_id).await;
    assert!(first.contains("The secret DEMO was given"), "{first}");
    assert!(!first.contains("horse"), "{first}");
    assert_eq!(wrote(&f, &run_id, "seen").await, VALUE);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refusal_resumes_the_run_set_aside() {
    let (f, run_id) = set_aside(None).await;
    let refuse = format!("/runs/{run_id}/nodes/w/secret-requests/DEMO/refuse");
    post(&f.daemon, &refuse, json!({})).await;
    let run = resumed(&f, &run_id).await;
    assert_eq!(run["nodes"]["w"]["status"], "running", "{run:#}");
    assert_eq!(requests(&run), ["refused"]);
    let first = first_message(&f, &run_id).await;
    assert!(first.contains("The secret DEMO was refused"), "{first}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_answer_closes_the_request() {
    let (f, run_id) = set_aside(None).await;
    let reply = json!({ "text": "do without" });
    post(&f.daemon, &format!("/runs/{run_id}/nodes/w/reply"), reply).await;
    let run = resumed(&f, &run_id).await;
    assert_eq!(run["nodes"]["w"]["status"], "running", "{run:#}");
    assert_eq!(requests(&run), ["unanswered"]);
    let refused = wrote(&f, &run_id, "refused").await;
    assert!(refused.contains("nobody gave the secret DEMO"), "{refused}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_run_resumed_with_no_answer_still_waits_for_the_secret() {
    let (f, run_id) = set_aside(None).await;
    let resume = json!({ "kind": "resume_run" });
    post(&f.daemon, &format!("/runs/{run_id}/commands"), resume).await;
    let run = resumed(&f, &run_id).await;
    let wait = &run["nodes"]["w"]["awaiting"];
    assert_eq!(wait["secret"], "DEMO", "{run:#}");
    assert_eq!(requests(&run), ["open"], "{run:#}");
    let refused = wrote(&f, &run_id, "refused").await;
    assert!(refused.contains("nobody gave it yet"), "{refused}");

    // Its session is back on its Runner: the secret goes there.
    assert_eq!(put(&f.daemon, &run_id, VALUE).await, 200);
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let told = || std::fs::read_to_string(clone.join("told")).unwrap_or_default();
    until(|| told().contains("The secret DEMO was given"), "told").await;
    assert_eq!(requests(&run_state(&f.daemon, &run_id).await), ["given"]);
}
