//! A Run set aside just after its agent spoke (CORE-763), at the
//! runner-contract seam: nothing said is lost. The Relais de transcript has no
//! beat during these tests, so the daemon's mirror holds only what the Mise de
//! côté itself asks for:
//!
//! - all the Runner's transcript is in the mirror before the Run leaves, what
//!   the agent writes as its session stops included;
//! - so is it when the Run is set aside again, from the Runner it resumed on,
//!   which starts from what the mirror already holds.

use std::path::{Path, PathBuf};

use serde_json::json;

use crate::provided_runner::{agent_fixture_with, create_run, runner_worktree, wait_node, Fixture};
use crate::provided_runner_background_work::{append, mirrored, runner_transcript};
use crate::provided_runner_resume_point::{asks_with_its_resume_point, post, RUNNER_B};
use crate::provided_runner_set_aside::resumed;
use crate::test_extension::runners::RUNNER;

/// Asks once the test says so (`ASK`), then sits; resumed, it only sits. As
/// its session stops, it writes a last line in the transcript `TRANSCRIPT`
/// names.
const WRITES_AS_IT_STOPS: &str = "trap 'said=$(cat TRANSCRIPT) && \
     echo \"{\\\"type\\\":\\\"last\\\"}\" >> \"$said\"; exit' HUP TERM; \
     if [ ! -f untracked.txt ]; then \
     echo 'work in progress' > untracked.txt; \
     while [ ! -f ASK ]; do sleep 0.05; done; \
     pdo wait-user --message 'which colour?'; \
     fi; \
     while :; do sleep 0.1; done";

fn says(what: &str) -> String {
    let message = json!({ "role": "user", "content": what });
    format!("{}\n", json!({ "type": "user", "message": message }))
}

/// `w` speaks on its Runner, its Run set aside at once: its transcript there,
/// whole in the mirror.
async fn speaks_then_is_set_aside(f: &Fixture, run_id: &str, clone: &Path, what: &str) -> PathBuf {
    let on_runner = runner_transcript(f, run_id, clone).await;
    std::fs::write(clone.join("TRANSCRIPT"), on_runner.to_str().unwrap()).unwrap();
    append(&on_runner, &says(what));
    let left = post(&f.daemon, &format!("/runs/{run_id}/set-aside"), json!({})).await;
    assert_eq!(left["nodes"], json!(["w"]), "{left}");
    let said = std::fs::read_to_string(&on_runner).unwrap();
    assert!(said.contains(what), "{said}");
    assert!(said.ends_with("{\"type\":\"last\"}\n"), "{said}");
    let kept = std::fs::read_to_string(mirrored(f, run_id).await).unwrap();
    assert_eq!(kept, said, "the mirror holds all that was said");
    on_runner
}

/// Set aside just after it spoke, resumed on `to`, then set aside again.
async fn nothing_said_is_lost(to: &str) {
    let to = to.to_string();
    let f = agent_fixture_with(|setup| {
        setup.tmux_cmd = Some(WRITES_AS_IT_STOPS.to_string());
        setup.completion_wait_ms = 1_500;
        setup.resume_to = Some(to);
        setup.transcript_ms = 600_000;
    })
    .await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    append(
        &runner_transcript(&f, &run_id, &clone).await,
        &says("the code word is AUBERGINE"),
    );
    asks_with_its_resume_point(&f, &run_id, &clone).await;
    speaks_then_is_set_aside(&f, &run_id, &clone, "no, it is MEDLAR").await;

    let resume = json!({ "kind": "resume_run" });
    post(&f.daemon, &format!("/runs/{run_id}/commands"), resume).await;
    resumed(&f, &run_id).await;
    wait_node(&f.daemon, &run_id, "w", "awaiting_user").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let on_runner = runner_transcript(&f, &run_id, &clone).await;
    let back = std::fs::read_to_string(&on_runner).unwrap();
    for said in ["AUBERGINE", "MEDLAR", "\"last\""] {
        assert!(back.contains(said), "{said} resumed with: {back}");
    }
    speaks_then_is_set_aside(&f, &run_id, &clone, "and now QUINCE").await;
}

#[tokio::test]
async fn resumed_where_it_was_the_agent_has_all_that_was_said() {
    nothing_said_is_lost(RUNNER).await;
}

#[tokio::test]
async fn resumed_on_another_runner_the_agent_has_all_that_was_said() {
    nothing_said_is_lost(RUNNER_B).await;
}
