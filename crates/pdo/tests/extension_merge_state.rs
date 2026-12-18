//! The État de fusion of a Run against the real daemon, with the test
//! extension and real git repositories: Runs that commit through their
//! delivery, whose work the test then merges into the source branch by a
//! squash, a merge commit, a fast-forward or a rebase.
//!
//! - A merged Run reads « merged » with the date of the commit that
//!   integrated it; one whose work is not in its source, « not merged »; one
//!   without commit, « no deliverable ».
//! - Archived (its branch cleaned), a Run is « archived » and its Fusion
//!   stays readable: its head comes from its event log.
//! - A multi-repo Run gives the detail per repository, « merged » only once
//!   every repository is; a repository gone is « unreadable », never « not
//!   merged »; so is a secondary whose head is lost.
//! - `pdo ext test merge <id>` reads the same as the route.

use std::path::Path;

use serde_json::{json, Value};

use crate::common::flow::{
    complete_node, git, git_init, post_json, solo_pipeline_yaml, wait_node_status, wait_run_status,
    worktree, write_pipeline,
};
use crate::common::TestDaemon;
use crate::test_extension::{Refusal, TestExtension};

pub(crate) async fn daemon() -> TestDaemon {
    let (ext, _control) = TestExtension::new(Refusal::Nothing);
    TestDaemon::spawn_with_extensions(
        |repo| {
            write_pipeline(repo, "solo", &solo_pipeline_yaml("solo", false))?;
            git_init(repo)
        },
        ext.boxed(),
    )
    .await
    .unwrap()
}

/// The État de fusion the test extension reads for `run_id`.
pub(crate) async fn merge(daemon: &TestDaemon, run_id: &str) -> Value {
    daemon
        .get_json(&format!("/ext/test/runs/{run_id}/merge"))
        .await["merge"]
        .clone()
}

/// `git` in `dir` at the commit date `date`.
pub(crate) fn git_at(dir: &Path, date: &str, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .env("GIT_COMMITTER_DATE", date)
        .env("GIT_AUTHOR_DATE", date)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// `POST /runs` for `solo` with `body` merged in; answers the run id.
pub(crate) async fn launch(daemon: &TestDaemon, body: Value) -> String {
    let mut request = json!({
        "pipeline": "solo",
        "input": "go",
        "target_repo": daemon.target_repo(),
        "source_branch": "main",
    });
    request
        .as_object_mut()
        .unwrap()
        .extend(body.as_object().unwrap().clone());
    let (status, created) = post_json(daemon, "/runs", request).await;
    assert_eq!(status, 201, "{created}");
    let run_id = created["run_id"].as_str().unwrap().to_string();
    wait_node_status(daemon, &run_id, "worker", "running").await;
    run_id
}

/// Complete the worker of `run_id`, PDO committing what it left, and wait for
/// the Run to complete.
pub(crate) async fn finish(daemon: &TestDaemon, run_id: &str) {
    let (status, body) = complete_node(daemon, run_id, "worker").await;
    assert_eq!(status, 200, "{body}");
    wait_run_status(daemon, run_id, "completed").await;
}

/// A completed Run whose worker wrote `file`, committed by its delivery.
async fn run_writing(daemon: &TestDaemon, file: &str) -> String {
    let run_id = launch(daemon, json!({})).await;
    std::fs::write(worktree(daemon, run_id.as_str()).join(file), "work\n").unwrap();
    finish(daemon, &run_id).await;
    run_id
}

/// Archive `run_id`, forced: these Runs' work is often not merged (not
/// retained), and their État de fusion, not the check, is what is read.
pub(crate) async fn archive(daemon: &TestDaemon, run_id: &str) {
    let (status, body) = post_json(
        daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "cleanup_run", "force": true }),
    )
    .await;
    assert!((200..300).contains(&status), "cleanup_run: {status} {body}");
    wait_run_status(daemon, run_id, "archived").await;
    daemon.teardowns_settled().await;
}

pub(crate) fn branch(run_id: &str) -> String {
    format!("pdo/run-{run_id}")
}

#[tokio::test]
async fn a_squashed_run_is_merged_a_pending_one_not_and_one_without_commit_has_no_deliverable() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let a = run_writing(&daemon, "a.txt").await;
    let b = run_writing(&daemon, "b.txt").await;
    let c = launch(&daemon, json!({})).await;
    finish(&daemon, &c).await;

    git(&repo, &["merge", "-q", "--squash", &branch(&a)]);
    git_at(
        &repo,
        "2026-11-30T09:15:00+01:00",
        &["commit", "-q", "-m", "squash A"],
    );

    let read = merge(&daemon, &a).await;
    assert_eq!(read["status"], "merged", "{read}");
    assert_eq!(read["merged_at"], "2026-11-30T08:15:00Z");
    assert_eq!(read["archived"], false);
    assert_eq!(
        read["repos"],
        json!([{
            "repo": daemon.target_repo(),
            "source_branch": "main",
            "status": "merged",
            "merged_at": "2026-11-30T08:15:00Z",
        }])
    );
    let read = merge(&daemon, &b).await;
    assert_eq!(read["status"], "not_merged", "{read}");
    assert_eq!(read["repos"][0]["status"], "not_merged");
    let read = merge(&daemon, &c).await;
    assert_eq!(read["status"], "no_deliverable", "{read}");
    assert_eq!(read["repos"], json!([]));
    assert_eq!(merge(&daemon, "no-such-run").await, Value::Null);

    // Archived, its branch cleaned: archived, and still not merged.
    archive(&daemon, &b).await;
    assert!(
        pdo_workspace::adapters::git::revisions::rev_parse(&repo, &branch(&b)).is_none(),
        "the branch is cleaned"
    );
    let read = merge(&daemon, &b).await;
    assert_eq!(
        (&read["status"], &read["archived"]),
        (&json!("not_merged"), &json!(true)),
        "{read}"
    );
    archive(&daemon, &c).await;
    assert_eq!(merge(&daemon, &c).await["status"], "no_deliverable");

    // The command line of the test extension reads the same.
    let (status, out) = post_json(
        &daemon,
        "/ext-cli/test",
        json!({ "args": ["merge", b], "stdin": "" }),
    )
    .await;
    assert_eq!(status, 200, "{out}");
    let stdout = base64_decode(out["stdout"].as_str().unwrap());
    assert_eq!(
        serde_json::from_str::<Value>(&stdout).unwrap(),
        merge(&daemon, &b).await
    );
}

#[tokio::test]
async fn merge_fast_forward_and_rebase_merge_at_the_integrating_commit_even_once_cleaned() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let merged = run_writing(&daemon, "m.txt").await;
    let forwarded = run_writing(&daemon, "f.txt").await;
    let rebased = run_writing(&daemon, "r.txt").await;

    // Cleaned first: its head comes from the event log.
    archive(&daemon, &merged).await;
    let head = merged_head(&daemon, &merged).await;
    git_at(
        &repo,
        "2026-11-30T10:00:00Z",
        &["merge", "-q", "--no-ff", "-m", "merge", &head],
    );
    let read = merge(&daemon, &merged).await;
    assert_eq!(
        (&read["status"], &read["merged_at"], &read["archived"]),
        (
            &json!("merged"),
            &json!("2026-11-30T10:00:00Z"),
            &json!(true)
        ),
        "{read}"
    );

    // A fast-forward: the date of the Run's head, the integrating commit.
    let forwarded_head = git(&repo, &["rev-parse", &branch(&forwarded)]);
    let rebase_onto = git(&repo, &["rev-parse", "main"]);
    git(&repo, &["checkout", "-q", "-b", "ff", &branch(&forwarded)]);
    git(&repo, &["merge", "-q", "--no-edit", &rebase_onto]);
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["merge", "-q", "--ff-only", "ff"]);
    let read = merge(&daemon, &forwarded).await;
    assert_eq!(read["status"], "merged", "{read}");
    let date = git(&repo, &["show", "-s", "--format=%cI", &forwarded_head]);
    let date = chrono::DateTime::parse_from_rfc3339(&date)
        .unwrap()
        .with_timezone(&chrono::Utc)
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    // The merge `ff` took main in, so its first parent is the Run's head:
    // the head is what entered main.
    assert_eq!(read["merged_at"], date);

    // A rebase onto the source, then a fast-forward of the copy.
    git(
        &repo,
        &["checkout", "-q", "-b", "rebased", &branch(&rebased)],
    );
    git_at(&repo, "2026-11-30T11:00:00Z", &["rebase", "-q", "main"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["merge", "-q", "--ff-only", "rebased"]);
    let read = merge(&daemon, &rebased).await;
    assert_eq!(
        (&read["status"], &read["merged_at"]),
        (&json!("merged"), &json!("2026-11-30T11:00:00Z")),
        "{read}"
    );
}

/// The head the event log of the archived `run_id` keeps.
async fn merged_head(daemon: &TestDaemon, run_id: &str) -> String {
    let events = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    let archived = events
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "run_archived")
        .expect("archived")
        .clone();
    archived["payload"]["heads"][daemon.target_repo()]
        .as_str()
        .expect("the archive keeps the head of the primary")
        .to_string()
}

#[tokio::test]
async fn a_multi_repo_run_is_merged_once_every_repository_is_and_a_gone_one_is_unreadable() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let lib_dir = tempfile::tempdir().unwrap();
    let lib = lib_dir.path().join("lib");
    git_init(&lib).unwrap();
    let lib_path = lib.to_string_lossy().to_string();
    let run_id = launch(
        &daemon,
        json!({
            "target_repos": [
                { "repo": daemon.target_repo(), "base_branch": "main" },
                { "repo": lib_path, "base_branch": "main" },
            ],
        }),
    )
    .await;
    // The agent writes in both repositories; it commits in the secondary
    // itself (PDO delivers the primary only).
    std::fs::write(worktree(&daemon, &run_id).join("api.txt"), "api\n").unwrap();
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    let alias = run["target_repos"][0]["alias"]
        .as_str()
        .unwrap()
        .to_string();
    let snapshot = repo
        .join(".pdo")
        .join("runs")
        .join(&run_id)
        .join("repos")
        .join(&alias);
    std::fs::write(snapshot.join("sdk.txt"), "sdk\n").unwrap();
    git(&snapshot, &["add", "sdk.txt"]);
    git(&snapshot, &["commit", "-q", "-m", "sdk"]);
    let lib_head = git(&snapshot, &["rev-parse", "HEAD"]);
    finish(&daemon, &run_id).await;

    let read = merge(&daemon, &run_id).await;
    assert_eq!(read["status"], "not_merged", "{read}");
    let repos = read["repos"].as_array().unwrap();
    assert_eq!(repos.len(), 2, "{read}");
    assert_eq!(repos[0]["repo"], daemon.target_repo());
    assert_eq!(repos[1]["repo"], lib_path);

    // Only the primary merged: still not merged, the detail says which.
    git_at(
        &repo,
        "2026-11-30T12:00:00Z",
        &["merge", "-q", "--no-ff", "-m", "api", &branch(&run_id)],
    );
    let read = merge(&daemon, &run_id).await;
    assert_eq!(read["status"], "not_merged");
    assert_eq!(read["repos"][0]["status"], "merged");
    assert_eq!(read["repos"][1]["status"], "not_merged");

    // Cleaned, then the secondary merged by the head the archive kept.
    archive(&daemon, &run_id).await;
    git_at(
        &lib,
        "2026-11-30T13:00:00Z",
        &["merge", "-q", "--no-ff", "-m", "sdk", &lib_head],
    );
    let read = merge(&daemon, &run_id).await;
    assert_eq!(
        (&read["status"], &read["merged_at"]),
        (&json!("merged"), &json!("2026-11-30T13:00:00Z")),
        "the latest date of its repositories: {read}"
    );

    // The secondary gone: unreadable, never not merged.
    std::fs::remove_dir_all(&lib).unwrap();
    let read = merge(&daemon, &run_id).await;
    assert_eq!(read["status"], "unreadable", "{read}");
    assert_eq!(read["repos"][1]["status"], "unreadable");
    assert!(read["repos"][1]["reason"].is_string());
}

/// A secondary whose snapshot is gone before any archive kept its head: its
/// commits are unknown, so it is unreadable, never left out as « no commit ».
#[tokio::test]
async fn a_secondary_whose_head_is_lost_is_unreadable() {
    let daemon = daemon().await;
    let lib_dir = tempfile::tempdir().unwrap();
    let lib = lib_dir.path().join("lib");
    git_init(&lib).unwrap();
    let run_id = launch(
        &daemon,
        json!({
            "target_repos": [
                { "repo": daemon.target_repo(), "base_branch": "main" },
                { "repo": lib.to_string_lossy(), "base_branch": "main" },
            ],
        }),
    )
    .await;
    finish(&daemon, &run_id).await;
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    let alias = run["target_repos"][0]["alias"]
        .as_str()
        .unwrap()
        .to_string();
    let snapshot = daemon
        .repo_root()
        .join(".pdo")
        .join("runs")
        .join(&run_id)
        .join("repos")
        .join(&alias);
    git(
        &lib,
        &["worktree", "remove", "--force", &snapshot.to_string_lossy()],
    );

    let read = merge(&daemon, &run_id).await;
    assert_eq!(read["status"], "unreadable", "{read}");
    assert_eq!(read["repos"].as_array().unwrap().len(), 1, "{read}");
    assert_eq!(read["repos"][0]["status"], "unreadable");
}

fn base64_decode(text: &str) -> String {
    use base64::Engine;
    String::from_utf8(
        base64::engine::general_purpose::STANDARD
            .decode(text)
            .unwrap(),
    )
    .unwrap()
}
