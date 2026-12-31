//! The relaunch of a node after the loss of its provided Runner (CORE-528):
//! its conversation is looked for in the daemon's mirror before the Run is
//! assigned again, its new Affectation is asked as the Run's creator, and it
//! resumes on whichever Runner the Run moves to, the embedded one included.

use std::time::Duration;

use serde_json::{json, Value};

use crate::provided_runner::{
    agent_fixture_with, create_run, events, run_state, runner_worktree, wait_for, wait_node,
    worktree,
};
use crate::provided_runner_resume_point::{
    asks_with_its_resume_point, completes, holds_a_conversation, lose_the_runner, on_two_runners,
    post, project_dir, until, waiting_with_its_resume_point, RUNNER_B,
};
use crate::provided_runner_set_aside::first_message;
use crate::test_extension::runners::RUNNER;

/// Where the embedded Runner's `claude` keeps the conversations of `dir`.
fn embedded_project_dir(
    daemon: &crate::common::TestDaemon,
    dir: &std::path::Path,
) -> std::path::PathBuf {
    daemon
        .home()
        .join(".claude/projects")
        .join(pdo_harness::claude_transcript::encode_working_dir(dir))
}

async fn recover(daemon: &crate::common::TestDaemon, run_id: &str) -> Value {
    post(
        daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "recover_node", "node_id": "w", "iter": 1 }),
    )
    .await
}

#[tokio::test]
async fn a_node_relaunched_on_the_embedded_runner_resumes_its_conversation_from_the_mirror() {
    let f = agent_fixture_with(|setup| {
        on_two_runners(setup);
        setup.relaunch_to = None;
    })
    .await;
    let run_id = create_run(&f.daemon).await;
    let clone = waiting_with_its_resume_point(&f, &run_id, true).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;
    lose_the_runner(&f, &run_id, &clone).await;

    let body = recover(&f.daemon, &run_id).await;
    assert_eq!(body["mechanism"], "reattach", "{body}");
    assert!(body.get("reason").is_none(), "{body}");

    let run = run_state(&f.daemon, &run_id).await;
    assert!(
        run.get("runner").is_none(),
        "on the embedded Runner: {run:#}"
    );
    let here = worktree(&f.daemon, &run_id);
    // Its Point de reprise, restored on the daemon's disk.
    assert!(here.join("untracked.txt").is_file(), "{}", here.display());
    // Its conversation, from the mirror, where the embedded `claude` reads it.
    let project = embedded_project_dir(&f.daemon, &here);
    let conversation = std::fs::read_to_string(project.join(format!("{sid}.jsonl")))
        .unwrap_or_else(|e| panic!("{}: {e}", project.display()));
    assert!(conversation.contains("AUBERGINE"), "{conversation}");
    assert!(project.join(&sid).join("subagents/agent-1.jsonl").is_file());
    assert_eq!(f.daemon.pinned_session_id(&run_id, "w").await, sid);
    let first = std::fs::read_to_string(here.join(".pdo/prompts/w-iter-1.resume.md")).unwrap();
    assert!(first.contains("was lost"), "{first}");

    // Its new Affectation was asked as whoever created the Run.
    let asked = f.control.runners.requests();
    let created = asked.first().expect("the creation's Affectation");
    let relaunch = asked
        .iter()
        .find(|r| r.relaunch_of.is_some())
        .expect("the relaunch's Affectation");
    assert!(relaunch.actor.is_some(), "{relaunch:?}");
    assert_eq!(relaunch.actor, created.actor);
}

/// `w` on a Runner: leaves an untracked file, asks once the test says so
/// (`ASK`), then its session dies once the test says so (`DIE`). Started
/// again where that file is: writes its output from it and completes.
const ASKS_THEN_DIES: &str = "if [ -f untracked.txt ]; then \
     mkdir -p .pdo/artifacts/w/iter-1/out; \
     printf 'resumed with %s\\n' \"$(cat untracked.txt)\" > .pdo/artifacts/w/iter-1/out/output.md; \
     pdo complete; sleep 600; \
     else echo 'work in progress' > untracked.txt; \
     while [ ! -f ASK ]; do sleep 0.05; done; \
     pdo wait-user --message 'which colour?'; \
     while [ ! -f DIE ]; do sleep 0.05; done; exit 5; fi";

#[tokio::test]
async fn a_recover_looks_for_the_conversation_in_the_mirror_before_the_run_moves() {
    died_then_lost_resumes_on_b("recover").await;
}

#[tokio::test]
async fn a_retry_of_a_node_whose_session_died_before_its_runner_was_lost_resumes_too() {
    died_then_lost_resumes_on_b("retry").await;
}

/// Resumed where its untracked file is, it waits for what is typed.
const ASKS_AND_STILL_WAITS: &str = "if [ -f untracked.txt ]; then cat >> told; \
     else echo 'work in progress' > untracked.txt; \
     while [ ! -f ASK ]; do sleep 0.05; done; \
     pdo wait-user --message 'which colour?' --option blue --option green; sleep 600; fi";

/// It waited for a person when its Runner was lost: its new Tentative still
/// does, with the same question (CORE-563).
#[tokio::test]
async fn a_node_that_waited_when_its_runner_was_lost_still_waits_once_relaunched() {
    let f = agent_fixture_with(|setup| {
        on_two_runners(setup);
        setup.tmux_cmd = Some(ASKS_AND_STILL_WAITS.to_string());
    })
    .await;
    let run_id = create_run(&f.daemon).await;
    let clone = waiting_with_its_resume_point(&f, &run_id, true).await;
    lose_the_runner(&f, &run_id, &clone).await;

    let body = recover(&f.daemon, &run_id).await;
    assert_eq!(body["mechanism"], "reattach", "{body}");
    let first = first_message(&f, &run_id).await;
    assert!(first.contains("was lost"), "{first}");
    assert!(first.contains("nobody answered yet"), "{first}");
    assert!(!first.contains("carry on"), "{first}");
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let node = &run["nodes"]["w"];
    assert_eq!(node["status"], "awaiting_user", "{run:#}");
    assert_eq!(node["awaiting"]["message"], "which colour?", "{run:#}");
    assert_eq!(node["awaiting"]["options"], json!(["blue", "green"]));
    let log = events(&f.daemon, &run_id).await;
    let started = log.iter().rfind(|e| e["kind"] == "node_started").unwrap();
    assert_eq!(started["payload"]["attempt"], 2, "{started:#}");
}

/// `w`'s session dies on [`RUNNER`], then [`RUNNER`] is lost; `gesture`
/// (`recover` or `retry`) resumes its conversation on [`RUNNER_B`].
async fn died_then_lost_resumes_on_b(gesture: &str) {
    let f = agent_fixture_with(|setup| {
        on_two_runners(setup);
        setup.tmux_cmd = Some(ASKS_THEN_DIES.to_string());
    })
    .await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    holds_a_conversation(&f, &run_id, &clone).await;
    asks_with_its_resume_point(&f, &run_id, &clone).await;
    let sid = f.daemon.pinned_session_id(&run_id, "w").await;

    // Its session dies first, then its Runner is lost: the node was not
    // interrupted by the loss, but its Run must leave that Runner.
    std::fs::write(clone.join("DIE"), "").unwrap();
    let run = wait_for(
        &f.daemon,
        &run_id,
        "w interrupted",
        Duration::from_secs(30),
        |r| r["nodes"]["w"]["status"] == "interrupted",
    )
    .await;
    assert!(
        run["nodes"]["w"]["failure_reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("session_died")),
        "{run:#}"
    );
    f.control.runners.kill(RUNNER);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while !events(&f.daemon, &run_id)
        .await
        .iter()
        .any(|e| e["kind"] == "run_assigned" && e["payload"]["lost"].as_str().is_some())
    {
        assert!(
            std::time::Instant::now() < deadline,
            "the loss never recorded"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let _ = std::fs::remove_dir_all(project_dir(&f, &clone));

    let body = match gesture {
        "recover" => recover(&f.daemon, &run_id).await,
        _ => {
            post(
                &f.daemon,
                &format!("/runs/{run_id}/nodes/w/retry"),
                json!({}),
            )
            .await
        }
    };
    assert_eq!(body["mechanism"], "reattach", "{body}");
    assert!(body.get("reason").is_none(), "{body}");

    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let on_b = runner_worktree(&f.daemon, &run_id).await;
    until("the conversation on B", Duration::from_secs(10), || {
        std::fs::read_to_string(project_dir(&f, &on_b).join(format!("{sid}.jsonl")))
            .is_ok_and(|t| t.contains("AUBERGINE"))
    })
    .await;
    assert_eq!(
        completes(&f, &run_id).await,
        "resumed with work in progress\n"
    );
}
