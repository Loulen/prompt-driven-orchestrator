//! Archiving a Run of a Pipeline whose work is set aside (ADR-0133, CONTEXT.md
//! « Travail retenu »): its archive deletes its Point de reprise, the only one
//! to hold what it never committed nor pushed.
//!
//! - without `force` it is refused, `set_aside`, each file and commit named, the
//!   Run ended since or not; nothing is touched, and `force` archives it;
//! - the Runner it left has no say: gone, the archive still names the work;
//! - but for its secondary repositories, whose work only its copy there holds;
//! - a commit its agent pushed itself is not lost, whatever branch holds it;
//! - its remote out of reach, nobody can tell: refused, `unreadable`;
//! - without any work, it archives as ever.

use std::path::Path;

use serde_json::{json, Value};

use crate::common::flow::git;
use crate::provided_runner::{create_run, run_state, wait_node, Fixture, AGENT_YAML, PIPELINE};
use crate::provided_runner_ended_set_aside::{command, fixture, post};
use crate::provided_runner_git_project::secondary;
use crate::provided_runner_recover_moved::{converses, dir_on_runner};
use crate::provided_runner_resume_point::{hidden_ref, ISOLATED_YAML};
use crate::test_extension::runners::RUNNER;

/// A Run whose `w` left `untracked.txt` uncommitted then waited, `work` done
/// in its folder, set aside; cancelled then when `ended`.
async fn set_aside(f: &Fixture, isolated: bool, ended: bool, work: impl FnOnce(&Path)) -> String {
    let run_id = create_run(&f.daemon).await;
    is_set_aside(f, &run_id, isolated, ended, work).await;
    run_id
}

async fn is_set_aside(
    f: &Fixture,
    run_id: &str,
    isolated: bool,
    ended: bool,
    work: impl FnOnce(&Path),
) {
    wait_node(&f.daemon, run_id, "w", "awaiting_user").await;
    converses(f, run_id, "w", isolated).await;
    work(&dir_on_runner(f, run_id, isolated).await);
    let (status, body) = post(f, &format!("/runs/{run_id}/set-aside"), json!({})).await;
    assert_eq!(status, 200, "{body}");
    if ended {
        let (status, body) = command(f, run_id, json!({ "kind": "cancel_run" })).await;
        assert_eq!(status, 200, "{body}");
    }
}

/// `untracked.txt` committed in `dir`, never pushed: the commit.
fn commits_it(dir: &Path) -> String {
    git(dir, &["add", "untracked.txt"]);
    let who = ["-c", "user.email=t@t", "-c", "user.name=T"];
    git(
        dir,
        &[&who[..], &["commit", "-qm", "never pushed"]].concat(),
    );
    git(dir, &["rev-parse", "HEAD"])
}

async fn archive(f: &Fixture, run_id: &str, options: Value) -> (u16, Value) {
    let mut body = options;
    body["kind"] = "cleanup_run".into();
    let answer = command(f, run_id, body).await;
    f.daemon.teardowns_settled().await;
    answer
}

/// Archived without `force`, `run_id` is refused, `commits` and `files` named;
/// nothing of it is touched.
async fn is_refused(f: &Fixture, run_id: &str, commits: Value, files: Value) {
    let before = run_state(&f.daemon, run_id).await["status"].clone();
    let (status, refusal) = archive(f, run_id, json!({})).await;
    assert_eq!(status, 409, "{refusal}");
    assert_eq!(refusal["error"], "work_not_retained", "{refusal}");
    let repo = json!({
        "repo": f.daemon.target_repo(),
        "reason": "set_aside",
        "commits": commits,
        "files": files,
    });
    let lost = json!([{ "run_id": run_id, "repos": [repo] }]);
    assert_eq!(refusal["runs"], lost, "{refusal:#}");
    let (status, verdict) = archive(f, run_id, json!({ "dry_run": true })).await;
    assert_eq!((status, &verdict["retained"]), (200, &json!(false)));
    assert_eq!(verdict["runs"], lost, "{verdict:#}");
    assert_eq!(run_state(&f.daemon, run_id).await["status"], before);
    assert!(hidden_ref(&f.daemon, run_id).is_some(), "its work is kept");
}

#[tokio::test]
async fn its_uncommitted_file_refuses_its_archive_ended_or_not_whatever_became_of_its_runner() {
    let f = fixture(AGENT_YAML, RUNNER, false).await;
    let files = || json!(["worktree/untracked.txt"]);
    let aside = set_aside(&f, false, false, |_| {}).await;
    is_refused(&f, &aside, json!([]), files()).await;
    let ended = set_aside(&f, false, true, |_| {}).await;
    is_refused(&f, &ended, json!([]), files()).await;
    assert!(f.control.runners.cut(RUNNER, true));
    is_refused(&f, &ended, json!([]), files()).await;

    let (status, body) = archive(&f, &ended, json!({ "force": true })).await;
    assert_eq!((status, &body["status"]), (200, &json!("archived")));
}

#[tokio::test]
async fn its_commit_never_pushed_refuses_its_archive() {
    let f = fixture(AGENT_YAML, RUNNER, false).await;
    let mut sha = String::new();
    let run_id = set_aside(&f, false, true, |dir| sha = commits_it(dir)).await;
    let commits = json!([{ "sha": sha, "subject": "never pushed" }]);
    is_refused(&f, &run_id, commits, json!([])).await;
}

/// The daemon never learned that push: it asks the remote.
#[tokio::test]
async fn its_commit_the_agent_pushed_itself_refuses_nothing() {
    let f = fixture(AGENT_YAML, RUNNER, false).await;
    for (ended, to) in [(false, "HEAD"), (true, "HEAD:refs/heads/topic")] {
        let run_id = set_aside(&f, false, ended, |dir| {
            commits_it(dir);
            git(dir, &["push", "-q", "origin", to]);
        })
        .await;
        assert!(hidden_ref(&f.daemon, &run_id).is_some());
        let (status, body) = archive(&f, &run_id, json!({})).await;
        assert_eq!(
            (status, &body["status"]),
            (200, &json!("archived")),
            "{body}"
        );
    }
    let run_id = set_aside(&f, false, true, |dir| {
        commits_it(dir);
        git(dir, &["push", "-q", "origin", "HEAD"]);
        std::fs::write(dir.join("later.txt"), "not committed\n").unwrap();
    })
    .await;
    is_refused(&f, &run_id, json!([]), json!(["worktree/later.txt"])).await;
}

#[tokio::test]
async fn the_file_of_an_isolated_node_is_named_from_its_sub_worktree() {
    let f = fixture(ISOLATED_YAML, RUNNER, false).await;
    let run_id = set_aside(&f, true, true, |_| {}).await;
    let files = json!(["nodes/w/iter-1/untracked.txt"]);
    is_refused(&f, &run_id, json!([]), files).await;
}

/// In no Point de reprise, what it left in a secondary repository is only in
/// the copy of the Runner it left: asked there, and never read as clean.
#[tokio::test]
async fn the_file_of_a_secondary_repository_is_asked_of_the_runner_it_left() {
    let f = fixture(AGENT_YAML, RUNNER, false).await;
    let libs = tempfile::tempdir().unwrap();
    let lib = libs.path().join("lib");
    secondary(&lib);
    let repo = f.daemon.target_repo();
    let run = json!({
        "pipeline": PIPELINE,
        "input": "hello",
        "target_repo": repo,
        "target_repos": [{ "repo": repo }, { "repo": lib }],
    });
    let (status, created) = post(&f, "/runs", run).await;
    assert_eq!(status, 201, "{created}");
    let run_id = created["run_id"].as_str().unwrap();
    is_set_aside(&f, run_id, false, true, |dir| {
        std::fs::remove_file(dir.join("untracked.txt")).unwrap();
        std::fs::write(dir.join("../repos/lib/notes.txt"), "left\n").unwrap();
    })
    .await;
    is_refused(&f, run_id, json!([]), json!(["repos/lib/notes.txt"])).await;

    assert!(f.control.runners.cut(RUNNER, true));
    let (status, refusal) = archive(&f, run_id, json!({})).await;
    assert_eq!(status, 409, "{refusal}");
    let detail = refusal["runs"][0]["repos"][0]["detail"].as_str().unwrap();
    assert!(detail.contains("secondary repositories"), "{detail}");
}

#[tokio::test]
async fn its_remote_out_of_reach_refuses_its_archive() {
    let f = fixture(AGENT_YAML, RUNNER, false).await;
    let run_id = set_aside(&f, false, true, |_| {}).await;
    let remote = f.daemon.repo_root().join("remote.git");
    std::fs::rename(&remote, remote.with_extension("away")).unwrap();
    let (status, refusal) = archive(&f, &run_id, json!({})).await;
    assert_eq!(status, 409, "{refusal}");
    let repo = &refusal["runs"][0]["repos"][0];
    assert_eq!(repo["reason"], "unreadable", "{refusal:#}");
    let detail = repo["detail"].as_str().unwrap();
    assert!(detail.contains("resume point"), "{detail}");
}

#[tokio::test]
async fn without_any_work_it_archives_without_force() {
    let f = fixture(AGENT_YAML, RUNNER, false).await;
    for ended in [false, true] {
        let clean = |dir: &Path| std::fs::remove_file(dir.join("untracked.txt")).unwrap();
        let run_id = set_aside(&f, false, ended, clean).await;
        assert!(hidden_ref(&f.daemon, &run_id).is_some());
        let (status, body) = archive(&f, &run_id, json!({})).await;
        assert_eq!(
            (status, &body["status"]),
            (200, &json!("archived")),
            "{body}"
        );
    }
}
