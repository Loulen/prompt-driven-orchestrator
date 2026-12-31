//! A node resumed on another provided Runner (ADR-0133) whose harness shows
//! there a dialog only a person can answer, as Claude Code asks again on a
//! new machine to trust its managed settings: its resumed session is watched
//! as a launched one is (CORE-400), so the node turns « Awaiting you » instead
//! of staying « Running » on a terminal nobody reads.

use std::time::Duration;

use serde_json::json;

use crate::provided_runner::{agent_fixture_with, create_run, runner_worktree, wait_for, Fixture};
use crate::provided_runner_resume_point::{
    asks_with_its_resume_point, completes, holds_a_conversation, lose_the_runner, on_two_runners,
    post, until, RUNNER_B,
};

/// The managed settings' dialog of Claude Code, said shown (`shown-$1` under
/// the Runners' `$HOME`), then a wait for `$1` (the person's answer), then
/// enough lines to scroll it off the screen.
const DIALOG_UNTIL: &str = "touch \"$HOME/shown-$1\"; printf 'Managed settings\\nOnly accept if you trust your organization'\"'\"'s IT administration.\\n\\n 1. Yes, I trust these settings\\n 2. No, exit Claude Code\\n'; \
     while [ ! -f $1 ]; do sleep 0.05; done; \
     for i in $(seq 1 30); do echo \"working $i\"; done";

/// An agent whose harness asks at each start, launched or resumed. Launched:
/// once answered (`ANSWER_A`), leaves an untracked file, then asks once told
/// to (`ASK`). Resumed where that file is: once answered (`ANSWER_B`) and told
/// to end (`FINISH`), writes its output and completes. The answer files are distinct: the Point de
/// reprise carries the first one to the second Runner.
fn asks_at_each_start() -> String {
    format!(
        "dialog() {{ {DIALOG_UNTIL}; }}; \
         if [ -f untracked.txt ]; then dialog ANSWER_B; \
         while [ ! -f FINISH ]; do sleep 0.05; done; \
         mkdir -p .pdo/artifacts/w/iter-1/out; echo done > .pdo/artifacts/w/iter-1/out/output.md; \
         pdo complete; sleep 600; \
         else dialog ANSWER_A; echo 'work in progress' > untracked.txt; \
         while [ ! -f ASK ]; do sleep 0.05; done; \
         pdo wait-user --message 'which colour?'; sleep 600; fi"
    )
}

/// Within seconds of the dialog on screen: under the liveness sweep's 30 s.
const WITHIN_SECONDS: Duration = Duration::from_secs(15);

/// Until the dialog answered by `answer` is on screen: a Runner starts its
/// process, clones the Run and launches the session first, slow on a loaded
/// machine.
async fn until_shown(f: &Fixture, answer: &str) {
    let shown = f
        .daemon
        .repo_root()
        .join("runner-home")
        .join(format!("shown-{answer}"));
    until(
        &format!("the dialog of {answer} shown"),
        Duration::from_secs(60),
        || shown.exists(),
    )
    .await;
}

#[tokio::test]
async fn a_node_resumed_on_another_runner_awaits_the_dialog_its_harness_shows_there() {
    let f = agent_fixture_with(|setup| {
        on_two_runners(setup);
        setup.tmux_cmd = Some(asks_at_each_start());
    })
    .await;
    let run_id = create_run(&f.daemon).await;
    until_shown(&f, "ANSWER_A").await;
    // On the first Runner, its dialog answered: the watch of its launch is done.
    wait_for(&f.daemon, &run_id, "w awaiting on A", WITHIN_SECONDS, |r| {
        r["nodes"]["w"]["awaiting"]["cause"] == "harness_dialog"
    })
    .await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    std::fs::write(clone.join("ANSWER_A"), "1").unwrap();
    wait_for(&f.daemon, &run_id, "w answered on A", WITHIN_SECONDS, |r| {
        r["nodes"]["w"]["status"] == "running"
    })
    .await;
    holds_a_conversation(&f, &run_id, &clone).await;
    asks_with_its_resume_point(&f, &run_id, &clone).await;
    lose_the_runner(&f, &run_id, &clone).await;

    let body = post(
        &f.daemon,
        &format!("/runs/{run_id}/nodes/w/retry"),
        json!({}),
    )
    .await;
    assert_eq!(body["mechanism"], "reattach", "{body}");
    // FP of CORE-492: the dialog on B's terminal said nothing, the node
    // stayed « Running ».
    until_shown(&f, "ANSWER_B").await;
    let run = wait_for(&f.daemon, &run_id, "w awaiting on B", WITHIN_SECONDS, |r| {
        r["nodes"]["w"]["awaiting"]["cause"] == "harness_dialog"
    })
    .await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let on_b = runner_worktree(&f.daemon, &run_id).await;
    std::fs::write(on_b.join("ANSWER_B"), "1").unwrap();
    // The dialog came before the question it asked on A, still unanswered:
    // that one is back once the dialog is answered (CORE-563).
    wait_for(
        &f.daemon,
        &run_id,
        "w asking again on B",
        WITHIN_SECONDS,
        |r| {
            let wait = &r["nodes"]["w"]["awaiting"];
            wait["cause"] == "declared" && wait["message"] == "which colour?"
        },
    )
    .await;
    std::fs::write(on_b.join("FINISH"), "").unwrap();
    assert_eq!(completes(&f, &run_id).await, "done\n");
}
