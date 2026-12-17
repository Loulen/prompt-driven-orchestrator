//! Archiving a Run of a provided Runner asks the Runner what its clone holds
//! that the remote does not (CONTEXT.md « Travail retenu », revision 8),
//! against the real daemon, a real `pdo runner` and real repositories.
//!
//! - A clean clone changes nothing: the Run archives.
//! - Uncommitted files and commits never pushed in the clone refuse the
//!   archive, `runner_clone`, named with the Runner.
//! - A Runner cut off cannot tell: `runner_unreachable`, within seconds;
//!   `force` archives anyway.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::common::flow::{git, post_json};
use crate::provided_runner::{create_run, fixture, runner_worktree, script, wait_for, Fixture};
use crate::test_extension::runners::RUNNER;

/// A Run of the two scripts completed on the Runner, its branch merged into
/// `main` in the daemon's repository: its work there is retained, only its
/// clone remains to tell.
async fn completed_and_merged() -> (Fixture, String) {
    let f = fixture([script("a"), script("b")], |_| {}).await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to complete",
        Duration::from_secs(90),
        |r| r["status"] == "completed",
    )
    .await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    let repo = f.daemon.repo_root().to_path_buf();
    git(
        &repo,
        &["merge", "-q", "--ff-only", &format!("pdo/run-{run_id}")],
    );
    (f, run_id)
}

async fn cleanup(f: &Fixture, run_id: &str, options: Value) -> (u16, Value) {
    let mut body = json!({ "kind": "cleanup_run" });
    body.as_object_mut()
        .unwrap()
        .extend(options.as_object().unwrap().clone());
    let answer = post_json(&f.daemon, &format!("/runs/{run_id}/commands"), body).await;
    // An archive answers before its teardown: wait for it.
    f.daemon.teardowns_settled().await;
    answer
}

/// The repositories the verdict lists for `run_id`.
fn repos_of(body: &Value, run_id: &str) -> Vec<Value> {
    body["runs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["run_id"] == run_id)
        .unwrap_or_else(|| panic!("{run_id} is not listed: {body}"))["repos"]
        .as_array()
        .unwrap()
        .clone()
}

#[tokio::test]
async fn a_clean_clone_changes_nothing_to_the_verdict() {
    let (f, run_id) = completed_and_merged().await;
    let (code, verdict) = cleanup(&f, &run_id, json!({ "dry_run": true })).await;
    assert_eq!(code, 200, "{verdict}");
    assert_eq!(verdict["retained"], true, "{verdict}");
    let (code, body) = cleanup(&f, &run_id, json!({})).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(body["status"], "archived", "{body}");
}

#[tokio::test]
async fn the_clones_files_and_unpushed_commits_refuse_the_archive_and_a_cut_runner_cannot_tell() {
    let (f, run_id) = completed_and_merged().await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    std::fs::write(clone.join("kept.txt"), "committed, never pushed\n").unwrap();
    git(&clone, &["add", "kept.txt"]);
    git(
        &clone,
        &[
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=T",
            "commit",
            "-qm",
            "never pushed",
        ],
    );
    let head = git(&clone, &["rev-parse", "HEAD"]);
    std::fs::write(clone.join("notes.txt"), "never committed\n").unwrap();

    let (code, refusal) = cleanup(&f, &run_id, json!({})).await;
    assert_eq!(code, 409, "{refusal}");
    assert_eq!(refusal["error"], "work_not_retained", "{refusal}");
    assert_eq!(
        repos_of(&refusal, &run_id),
        [json!({
            "repo": f.daemon.target_repo(),
            "reason": "runner_clone",
            "commits": [{ "sha": head, "subject": "never pushed" }],
            "files": ["worktree/notes.txt"],
            "runner": RUNNER,
        })]
    );

    // Cut off, the Runner cannot tell: refused, within seconds.
    assert!(f.control.runners.cut(RUNNER, true));
    let asked = Instant::now();
    let (code, refusal) = cleanup(&f, &run_id, json!({})).await;
    let took = asked.elapsed();
    assert_eq!(code, 409, "{refusal}");
    let repos = repos_of(&refusal, &run_id);
    assert_eq!(repos.len(), 1, "{refusal}");
    assert_eq!(repos[0]["reason"], "runner_unreachable", "{refusal}");
    assert_eq!(repos[0]["runner"], RUNNER, "{refusal}");
    assert!(repos[0]["detail"].is_string(), "{refusal}");
    assert!(took < Duration::from_secs(10), "waited {took:?}");
    assert_eq!(
        f.daemon.get_json(&format!("/runs/{run_id}")).await["status"],
        "completed",
        "nothing is touched"
    );

    // Forced: archived anyway.
    let (code, body) = cleanup(&f, &run_id, json!({ "force": true })).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(body["status"], "archived", "{body}");
}
