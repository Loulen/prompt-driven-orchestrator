//! Archiving a Run checks first that its work is **retained** (CONTEXT.md
//! « Travail retenu »), against the real daemon and real repositories.
//!
//! - A commit on the Run's branch only is refused `409 work_not_retained`,
//!   listed, nothing touched; the dry run answers the same verdict in a
//!   `200`; squashed into its source, the Run archives.
//! - Accepted without question: no commit, a head another local branch holds
//!   (a repository without remote), a work squashed on the remote while the
//!   local source lags behind.
//! - Refused: uncommitted files, a commit in the detached snapshot of a
//!   writable secondary, a Fusion git cannot read.
//! - The cascade is checked whole: one child not retained refuses its parent.
//! - `force` archives anyway; `pdo run archive` and `pdo reap` speak it.
//! - A work merged on the remote after the last fetch is retained: refused as
//!   not integrated, PDO fetches once and checks the whole cascade again
//!   (`dry_run`, `retry_all` and `pdo reap` too). A fetch that fails keeps the
//!   refusal and says so, dated from the last fetch that succeeded even while
//!   another one runs; any other verdict fetches nothing.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::{json, Value};

use crate::cli_operator::pdo;
use crate::common::flow::{git, git_init, post_json, wait_node_status, wait_run_status, worktree};
use crate::common::TestDaemon;
use crate::extension_merge_state::{branch, daemon, finish, launch};

/// `cleanup_run` on `run_id` with `options` merged in.
async fn cleanup(daemon: &TestDaemon, run_id: &str, options: Value) -> (u16, Value) {
    let mut body = json!({ "kind": "cleanup_run" });
    body.as_object_mut()
        .unwrap()
        .extend(options.as_object().unwrap().clone());
    let answer = post_json(daemon, &format!("/runs/{run_id}/commands"), body).await;
    daemon.teardowns_settled().await;
    answer
}

async fn status(daemon: &TestDaemon, run_id: &str) -> Value {
    daemon.get_json(&format!("/runs/{run_id}")).await["status"].clone()
}

/// A completed Run whose worker wrote `file`, committed by its delivery.
async fn run_writing(daemon: &TestDaemon, file: &str) -> String {
    let run_id = launch(daemon, json!({})).await;
    std::fs::write(worktree(daemon, &run_id).join(file), "work\n").unwrap();
    finish(daemon, &run_id).await;
    run_id
}

/// A completed Run without commit.
async fn run_idle(daemon: &TestDaemon) -> String {
    let run_id = launch(daemon, json!({})).await;
    finish(daemon, &run_id).await;
    run_id
}

/// The repositories the refusal lists for `run_id`.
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
async fn a_commit_on_the_runs_branch_only_is_refused_then_archived_once_squashed() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let run_id = run_writing(&daemon, "a.txt").await;
    let head = git(&repo, &["rev-parse", &branch(&run_id)]);
    let subject = git(&repo, &["log", "-1", "--format=%s", &head]);

    let (code, refusal) = cleanup(&daemon, &run_id, json!({})).await;
    assert_eq!(code, 409, "{refusal}");
    assert_eq!(refusal["error"], "work_not_retained", "{refusal}");
    assert_eq!(
        repos_of(&refusal, &run_id),
        [json!({
            "repo": daemon.target_repo(),
            "reason": "not_integrated",
            "commits": [{ "sha": head, "subject": subject }],
            "files": [],
        })]
    );
    assert_eq!(
        status(&daemon, &run_id).await,
        "completed",
        "nothing touched"
    );
    assert!(worktree(&daemon, &run_id).is_dir(), "its worktree stays");

    // The dry run: the same verdict, a 200, nothing touched.
    let (code, verdict) = cleanup(&daemon, &run_id, json!({ "dry_run": true })).await;
    assert_eq!(code, 200, "{verdict}");
    assert_eq!(
        (&verdict["dry_run"], &verdict["retained"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(verdict["runs"], refusal["runs"]);
    assert_eq!(verdict["error"], "work_not_retained");
    assert_eq!(verdict["would_archive"], json!([run_id]));
    assert_eq!(status(&daemon, &run_id).await, "completed");
    assert_eq!(git(&repo, &["rev-parse", &branch(&run_id)]), head);

    // Squashed into its source: retained.
    git(&repo, &["merge", "-q", "--squash", &branch(&run_id)]);
    git(&repo, &["commit", "-q", "-m", "squash"]);
    let (code, verdict) = cleanup(&daemon, &run_id, json!({ "dry_run": true })).await;
    assert_eq!(
        (code, &verdict["retained"]),
        (200, &json!(true)),
        "{verdict}"
    );
    let (code, body) = cleanup(&daemon, &run_id, json!({})).await;
    assert_eq!(code, 200, "{body}");
    wait_run_status(&daemon, &run_id, "archived").await;
}

#[tokio::test]
async fn no_commit_or_a_head_another_local_branch_holds_is_retained() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let idle = run_idle(&daemon).await;
    let held = run_writing(&daemon, "b.txt").await;
    // An integration branch never pushed: the repository has no remote.
    git(&repo, &["branch", "integration/story", &branch(&held)]);
    assert_eq!(git(&repo, &["remote"]), "", "a repository without remote");

    for run_id in [&idle, &held] {
        let (code, body) = cleanup(&daemon, run_id, json!({})).await;
        assert_eq!(code, 200, "{run_id}: {body}");
        wait_run_status(&daemon, run_id, "archived").await;
    }
}

#[tokio::test]
async fn uncommitted_files_are_refused_then_archived_with_force() {
    let daemon = daemon().await;
    let run_id = run_idle(&daemon).await;
    let tree = worktree(&daemon, &run_id);
    std::fs::write(tree.join("notes.txt"), "left behind\n").unwrap();
    std::fs::write(tree.join("lib.rs"), "changed\n").unwrap();

    let (code, refusal) = cleanup(&daemon, &run_id, json!({})).await;
    assert_eq!(code, 409, "{refusal}");
    let repos = repos_of(&refusal, &run_id);
    assert_eq!(repos[0]["reason"], "uncommitted", "{refusal}");
    assert_eq!(repos[0]["commits"], json!([]));
    let mut files: Vec<_> = repos[0]["files"].as_array().unwrap().clone();
    files.sort_by_key(|f| f.as_str().unwrap().to_string());
    assert_eq!(files, [json!("lib.rs"), json!("notes.txt")]);

    let (code, body) = cleanup(&daemon, &run_id, json!({ "force": true })).await;
    assert_eq!(code, 200, "{body}");
    wait_run_status(&daemon, &run_id, "archived").await;
    assert!(!tree.exists(), "forced: the teardown went on");
}

#[tokio::test]
async fn a_commit_in_a_detached_secondary_snapshot_is_refused() {
    let daemon = daemon().await;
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
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    let alias = run["target_repos"][0]["alias"].as_str().unwrap();
    let snapshot = daemon
        .repo_root()
        .join(".pdo/runs")
        .join(&run_id)
        .join("repos")
        .join(alias);
    std::fs::write(snapshot.join("sdk.txt"), "sdk\n").unwrap();
    git(&snapshot, &["add", "sdk.txt"]);
    git(&snapshot, &["commit", "-q", "-m", "sdk"]);
    let sdk = git(&snapshot, &["rev-parse", "HEAD"]);
    finish(&daemon, &run_id).await;

    let (code, refusal) = cleanup(&daemon, &run_id, json!({})).await;
    assert_eq!(code, 409, "{refusal}");
    assert_eq!(
        repos_of(&refusal, &run_id),
        [json!({
            "repo": lib_path,
            "reason": "not_integrated",
            "commits": [{ "sha": sdk, "subject": "sdk" }],
            "files": [],
        })],
        "the primary, without commit, is retained"
    );
}

#[tokio::test]
async fn a_fusion_git_cannot_read_is_refused() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    git(&repo, &["branch", "dev"]);
    let run_id = launch(&daemon, json!({ "source_branch": "dev" })).await;
    std::fs::write(worktree(&daemon, &run_id).join("c.txt"), "work\n").unwrap();
    finish(&daemon, &run_id).await;
    // Its source branch gone, git cannot tell whether it holds the work.
    git(&repo, &["branch", "-D", "dev"]);

    let (code, refusal) = cleanup(&daemon, &run_id, json!({})).await;
    assert_eq!(code, 409, "{refusal}");
    let repos = repos_of(&refusal, &run_id);
    assert_eq!(repos[0]["reason"], "unreadable", "{refusal}");
    assert!(
        repos[0]["detail"].as_str().unwrap().contains("dev"),
        "{refusal}"
    );
}

#[tokio::test]
async fn one_child_not_retained_refuses_the_whole_cascade() {
    let daemon = daemon().await;
    let parent = launch(&daemon, json!({})).await;
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .header("X-PDO-Session-Run-Id", &parent)
        .header("X-PDO-Session-Node-Id", "worker")
        .json(&json!({
            "pipeline": "solo",
            "input": "child",
            "target_repo": daemon.target_repo(),
            "source_branch": "main",
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);
    let child = resp.json::<Value>().await.unwrap()["run_id"]
        .as_str()
        .unwrap()
        .to_string();
    wait_node_status(&daemon, &child, "worker", "running").await;
    std::fs::write(worktree(&daemon, &child).join("child.txt"), "work\n").unwrap();
    finish(&daemon, &child).await;
    finish(&daemon, &parent).await;

    let (code, refusal) = cleanup(&daemon, &parent, json!({})).await;
    assert_eq!(code, 409, "{refusal}");
    let listed: Vec<_> = refusal["runs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["run_id"].clone())
        .collect();
    assert_eq!(listed, [json!(child)], "the parent itself is retained");
    assert_eq!(status(&daemon, &parent).await, "completed");
    assert_eq!(
        status(&daemon, &child).await,
        "completed",
        "nothing touched"
    );

    let (_, verdict) = cleanup(&daemon, &parent, json!({ "dry_run": true })).await;
    assert_eq!(verdict["would_archive"], json!([child, parent]));

    let (code, body) = cleanup(&daemon, &parent, json!({ "force": true })).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(body["archived_children"], json!([child]));
    wait_run_status(&daemon, &parent, "archived").await;
}

#[tokio::test]
async fn the_cli_refuses_lists_reads_the_verdict_and_forces_and_reap_skips() {
    let daemon = daemon().await;
    let pending = run_writing(&daemon, "d.txt").await;
    let idle = run_idle(&daemon).await;

    let refused = pdo(&daemon, &["run", "archive", &pending]).await;
    assert_eq!(refused.code, Some(1), "{}", refused.stdout);
    assert!(
        refused.stderr.contains("not_integrated") && refused.stderr.contains("commit "),
        "{}",
        refused.stderr
    );
    assert!(refused.stderr.contains("--force"), "{}", refused.stderr);

    let verdict = pdo(&daemon, &["run", "archive", &pending, "--dry-run"]).await;
    assert!(
        verdict.ok().contains("archiving would lose work"),
        "{}",
        verdict.stdout
    );
    let json = pdo(&daemon, &["run", "archive", &idle, "--dry-run", "--json"])
        .await
        .json();
    assert_eq!(json["retained"], true, "{json}");
    assert_eq!(status(&daemon, &pending).await, "completed");
    assert_eq!(status(&daemon, &idle).await, "completed");

    // The janitor never forces: the pending Run is skipped and listed.
    let reaped = pdo(&daemon, &["reap", "--ttl-hours", "0"]).await;
    let out = reaped.ok();
    assert!(out.contains("skipped 1 run(s)"), "{out}");
    assert!(out.contains(&pending), "{out}");
    wait_run_status(&daemon, &idle, "archived").await;
    assert_eq!(status(&daemon, &pending).await, "completed");

    let forced = pdo(&daemon, &["run", "archive", &pending, "--force"]).await;
    assert_eq!(forced.ok(), format!("{pending} archived\n"));
    wait_run_status(&daemon, &pending, "archived").await;
}

#[tokio::test]
async fn a_work_squashed_on_the_remote_is_retained_while_the_local_source_lags() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let origin = tempfile::tempdir().unwrap();
    git(origin.path(), &["init", "-q", "--bare", "-b", "main"]);
    git(
        &repo,
        &["remote", "add", "origin", &origin.path().to_string_lossy()],
    );
    git(&repo, &["push", "-q", "-u", "origin", "main"]);
    let run_id = run_writing(&daemon, "e.txt").await;

    // Squashed into `main` on the remote, from another checkout: the local
    // `main` does not move, `origin/main` does.
    let other = tempfile::tempdir().unwrap();
    let checkout = other.path().join("checkout");
    let checkout_arg = checkout.to_string_lossy().to_string();
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "tmp",
            &checkout_arg,
            "origin/main",
        ],
    );
    git(&checkout, &["merge", "-q", "--squash", &branch(&run_id)]);
    git(&checkout, &["commit", "-q", "-m", "squash on the remote"]);
    git(&checkout, &["push", "-q", "origin", "tmp:main"]);
    git(&repo, &["worktree", "remove", "--force", &checkout_arg]);
    git(&repo, &["branch", "-D", "tmp"]);
    assert_ne!(
        git(&repo, &["rev-parse", "main"]),
        git(&repo, &["rev-parse", "origin/main"]),
        "the local source lags behind"
    );

    let (code, body) = cleanup(&daemon, &run_id, json!({})).await;
    assert_eq!(code, 200, "{body}");
    wait_run_status(&daemon, &run_id, "archived").await;
}

/// A remote of a repository, and a checkout of its own someone else merges
/// from: what lands there stays unknown to the repository until it fetches.
struct Remote {
    bare: PathBuf,
    checkout: PathBuf,
    _dir: tempfile::TempDir,
}

/// Give `repo` an `origin` its `main` tracks, never fetched from.
fn remote_of(repo: &Path) -> Remote {
    let dir = tempfile::tempdir().unwrap();
    let bare = dir.path().join("remote.git");
    let checkout = dir.path().join("checkout");
    let bare_arg = bare.to_string_lossy().to_string();
    git(
        dir.path(),
        &["init", "-q", "--bare", "-b", "main", &bare_arg],
    );
    git(repo, &["remote", "add", "origin", &bare_arg]);
    git(repo, &["push", "-q", "-u", "origin", "main"]);
    git(dir.path(), &["clone", "-q", &bare_arg, "checkout"]);
    git(&checkout, &["config", "user.email", "other@example.com"]);
    git(&checkout, &["config", "user.name", "Other"]);
    Remote {
        bare,
        checkout,
        _dir: dir,
    }
}

impl Remote {
    /// Merge the `refname` of the repository at `from` into the remote's
    /// `main` with `how` (`--no-ff`, `--squash`).
    fn merge(&self, from: &Path, refname: &str, how: &str) {
        let from = from.to_string_lossy().to_string();
        git(&self.checkout, &["fetch", "-q", &from, refname]);
        git(&self.checkout, &["merge", "-q", how, "FETCH_HEAD"]);
        if how == "--squash" {
            git(&self.checkout, &["commit", "-q", "-m", "squash the PR"]);
        }
        git(&self.checkout, &["push", "-q", "origin", "HEAD:main"]);
    }

    /// A commit of someone else on the remote's `main`.
    fn advance(&self) {
        git(
            &self.checkout,
            &["commit", "-q", "--allow-empty", "-m", "elsewhere"],
        );
        git(&self.checkout, &["push", "-q", "origin", "HEAD:main"]);
    }

    fn main(&self) -> String {
        git(&self.bare, &["rev-parse", "main"])
    }
}

/// What `repo` knows of its remote's `main`.
fn known_main(repo: &Path) -> String {
    git(repo, &["rev-parse", "origin/main"])
}

/// How a refusal ends after [`fetched_long_ago`].
const LONG_AGO: &str = "). Verdict as of the last fetch, 2026-12-28 13:42 UTC.";

/// Date the last fetch of `repo` from the 28th of December 2026.
fn fetched_long_ago(repo: &Path) -> SystemTime {
    let fetched = SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_465_320);
    let fetch_head = repo.join(".git/FETCH_HEAD");
    std::fs::write(&fetch_head, "0000\t\tbranch 'main' of elsewhere\n").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&fetch_head)
        .unwrap()
        .set_modified(fetched)
        .unwrap();
    fetched
}

/// Point `origin` of `repo` at a server that takes the connection and never
/// answers; it stops with the listener.
fn silence_origin(repo: &Path) -> std::net::TcpListener {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("git://{}/repo.git", listener.local_addr().unwrap());
    git(repo, &["remote", "set-url", "origin", &url]);
    listener
}

/// Until a fetch of `repo` runs: git empties `FETCH_HEAD` on its way in.
async fn fetch_running(repo: &Path) {
    let fetch_head = repo.join(".git/FETCH_HEAD");
    while std::fs::metadata(&fetch_head).unwrap().len() > 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// The refusal of `run_id` says the remote timed out, and dates its verdict
/// from [`fetched_long_ago`].
fn timed_out_and_dated((code, body): (u16, Value), run_id: &str) {
    assert_eq!(code, 409, "{body}");
    let detail = repos_of(&body, run_id)[0]["detail"].clone();
    let expected =
        format!("Could not refresh from the remote (git fetch did not finish within 10s{LONG_AGO}");
    assert_eq!(detail, json!(expected), "{body}");
}

/// A Run launched by the worker of `parent`.
async fn launch_child(daemon: &TestDaemon, parent: &str) -> String {
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .header("X-PDO-Session-Run-Id", parent)
        .header("X-PDO-Session-Node-Id", "worker")
        .json(&json!({
            "pipeline": "solo",
            "input": "child",
            "target_repo": daemon.target_repo(),
            "source_branch": "main",
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);
    let child = resp.json::<Value>().await.unwrap()["run_id"]
        .as_str()
        .unwrap()
        .to_string();
    wait_node_status(daemon, &child, "worker", "running").await;
    child
}

#[tokio::test]
async fn a_pr_merged_on_the_remote_after_the_last_fetch_is_archived() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let remote = remote_of(&repo);
    let run_id = run_writing(&daemon, "f.txt").await;
    remote.merge(&repo, &branch(&run_id), "--no-ff");
    assert_ne!(known_main(&repo), remote.main(), "nobody fetched");

    let (code, body) = cleanup(&daemon, &run_id, json!({})).await;
    assert_eq!(code, 200, "{body}");
    wait_run_status(&daemon, &run_id, "archived").await;
}

#[tokio::test]
async fn the_dry_run_refreshes_the_refs_and_archives_nothing() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let remote = remote_of(&repo);
    let run_id = run_writing(&daemon, "g.txt").await;
    remote.merge(&repo, &branch(&run_id), "--squash");

    let (code, verdict) = cleanup(&daemon, &run_id, json!({ "dry_run": true })).await;
    assert_eq!(
        (code, &verdict["retained"]),
        (200, &json!(true)),
        "{verdict}"
    );
    assert_eq!(status(&daemon, &run_id).await, "completed");
    assert!(worktree(&daemon, &run_id).is_dir(), "its worktree stays");
    assert_eq!(known_main(&repo), remote.main(), "the refs are refreshed");

    let (code, body) = cleanup(&daemon, &run_id, json!({})).await;
    assert_eq!(code, 200, "{body}");
    wait_run_status(&daemon, &run_id, "archived").await;
}

#[tokio::test]
async fn a_remote_that_cannot_be_read_keeps_the_refusal_and_dates_it() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let remote = remote_of(&repo);
    let run_id = run_writing(&daemon, "h.txt").await;
    let head = git(&repo, &["rev-parse", &branch(&run_id)]);
    let subject = git(&repo, &["log", "-1", "--format=%s", &head]);
    remote.merge(&repo, &branch(&run_id), "--no-ff");
    git(
        &repo,
        &["remote", "set-url", "origin", "/nonexistent/remote.git"],
    );
    let refused = |body: &Value, end: &str| {
        let repos = repos_of(body, &run_id);
        assert_eq!(repos.len(), 1, "{body}");
        assert_eq!(repos[0]["reason"], "not_integrated", "{body}");
        assert_eq!(
            repos[0]["commits"],
            json!([{ "sha": head, "subject": subject }])
        );
        let detail = repos[0]["detail"].as_str().unwrap().to_string();
        assert!(
            detail.starts_with("Could not refresh from the remote (")
                && detail.contains("/nonexistent/remote.git")
                && detail.ends_with(end)
                && !detail.contains('\n'),
            "{detail}"
        );
    };

    let (code, refusal) = cleanup(&daemon, &run_id, json!({})).await;
    assert_eq!(code, 409, "{refusal}");
    refused(&refusal, "). This repository was never fetched.");

    // Fetched once, long ago: the date of that fetch, which this one keeps.
    let fetched = fetched_long_ago(&repo);
    for options in [json!({}), json!({ "dry_run": true })] {
        let (_, refusal) = cleanup(&daemon, &run_id, options).await;
        refused(&refusal, LONG_AGO);
    }
    let fetch_head = std::fs::metadata(repo.join(".git/FETCH_HEAD")).unwrap();
    assert_eq!(fetch_head.modified().unwrap(), fetched);
    assert_eq!(status(&daemon, &run_id).await, "completed");
}

#[tokio::test]
async fn a_refusal_asked_while_an_abandoned_fetch_still_runs_is_dated() {
    // Ctrl-C on `pdo run archive`, or the page reloaded while its dialog
    // checks, then the same question at once.
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let _remote = remote_of(&repo);
    let run_id = run_writing(&daemon, "n.txt").await;
    let fetched = fetched_long_ago(&repo);
    let _silent = silence_origin(&repo);

    tokio::select! {
        answer = cleanup(&daemon, &run_id, json!({})) => {
            panic!("the caller leaves before the answer: {answer:?}")
        }
        () = fetch_running(&repo) => {}
    }
    timed_out_and_dated(cleanup(&daemon, &run_id, json!({})).await, &run_id);
    let fetch_head = std::fs::metadata(repo.join(".git/FETCH_HEAD")).unwrap();
    assert_eq!(fetch_head.modified().unwrap(), fetched);
}

#[tokio::test]
async fn two_refusals_that_overlap_are_both_dated() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let _remote = remote_of(&repo);
    let run_id = run_writing(&daemon, "o.txt").await;
    fetched_long_ago(&repo);
    let _silent = silence_origin(&repo);

    let (first, second) = tokio::join!(cleanup(&daemon, &run_id, json!({})), async {
        fetch_running(&repo).await;
        cleanup(&daemon, &run_id, json!({})).await
    });
    timed_out_and_dated(first, &run_id);
    timed_out_and_dated(second, &run_id);
}

#[tokio::test]
async fn a_work_never_merged_is_refused_as_before_once_the_remote_is_read() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let remote = remote_of(&repo);
    let run_id = run_writing(&daemon, "i.txt").await;
    remote.advance();

    let (code, refusal) = cleanup(&daemon, &run_id, json!({})).await;
    assert_eq!(code, 409, "{refusal}");
    let repos = repos_of(&refusal, &run_id);
    assert_eq!(repos[0]["reason"], "not_integrated", "{refusal}");
    assert_eq!(repos[0].get("detail"), None, "{refusal}");
    assert_eq!(known_main(&repo), remote.main(), "the remote was read");
}

#[tokio::test]
async fn a_verdict_the_remote_cannot_change_fetches_nothing() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let remote = remote_of(&repo);
    let known = known_main(&repo);
    let held = run_writing(&daemon, "j.txt").await;
    git(&repo, &["branch", "integration/story", &branch(&held)]);
    let dirty = run_idle(&daemon).await;
    std::fs::write(worktree(&daemon, &dirty).join("notes.txt"), "left\n").unwrap();
    let forced = run_writing(&daemon, "k.txt").await;
    remote.advance();

    let (code, body) = cleanup(&daemon, &held, json!({})).await;
    assert_eq!(code, 200, "{body}");
    let (code, refusal) = cleanup(&daemon, &dirty, json!({})).await;
    assert_eq!(code, 409, "{refusal}");
    assert_eq!(repos_of(&refusal, &dirty)[0]["reason"], "uncommitted");
    let (code, body) = cleanup(&daemon, &forced, json!({ "force": true })).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(known_main(&repo), known, "no fetch");
}

#[tokio::test]
async fn a_fetch_that_prunes_what_held_another_run_refuses_the_cascade() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let remote = remote_of(&repo);
    let parent = launch(&daemon, json!({})).await;
    let merged = launch_child(&daemon, &parent).await;
    let pushed = launch_child(&daemon, &parent).await;
    for (child, file) in [(&merged, "merged.txt"), (&pushed, "pushed.txt")] {
        std::fs::write(worktree(&daemon, child).join(file), "work\n").unwrap();
        finish(&daemon, child).await;
    }
    finish(&daemon, &parent).await;
    remote.merge(&repo, &branch(&merged), "--no-ff");
    // Pushed for a review, then its branch deleted on the remote: only the
    // tracking ref nobody pruned yet holds it.
    let review = format!("{}:refs/heads/review", branch(&pushed));
    git(&repo, &["push", "-q", "origin", &review]);
    git(&remote.bare, &["branch", "-q", "-D", "review"]);

    let (code, refusal) = cleanup(&daemon, &parent, json!({})).await;
    assert_eq!(code, 409, "{refusal}");
    assert_eq!(refusal["runs"].as_array().unwrap().len(), 1, "{refusal}");
    assert_eq!(
        repos_of(&refusal, &pushed)[0]["reason"],
        "not_integrated",
        "{refusal}"
    );
    for run_id in [&parent, &merged, &pushed] {
        assert_eq!(status(&daemon, run_id).await, "completed");
    }
}

#[tokio::test]
async fn a_secondary_merged_on_its_own_remote_is_archived() {
    let daemon = daemon().await;
    let lib_dir = tempfile::tempdir().unwrap();
    let lib = lib_dir.path().join("lib");
    git_init(&lib).unwrap();
    let remote = remote_of(&lib);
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
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    let alias = run["target_repos"][0]["alias"].as_str().unwrap();
    let snapshot = daemon
        .repo_root()
        .join(".pdo/runs")
        .join(&run_id)
        .join("repos")
        .join(alias);
    std::fs::write(snapshot.join("sdk.txt"), "sdk\n").unwrap();
    git(&snapshot, &["add", "sdk.txt"]);
    git(&snapshot, &["commit", "-q", "-m", "sdk"]);
    finish(&daemon, &run_id).await;
    remote.merge(&snapshot, "HEAD", "--no-ff");

    let (code, body) = cleanup(&daemon, &run_id, json!({})).await;
    assert_eq!(code, 200, "{body}");
    wait_run_status(&daemon, &run_id, "archived").await;
}

#[tokio::test]
async fn a_run_merged_on_the_remote_is_retried_without_force() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let remote = remote_of(&repo);
    let run_id = run_writing(&daemon, "l.txt").await;
    remote.merge(&repo, &branch(&run_id), "--no-ff");

    let (code, body) = post_json(
        &daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "retry_all" }),
    )
    .await;
    assert!((200..300).contains(&code), "{code} {body}");
    let twin = body["run_id"].as_str().unwrap_or_else(|| panic!("{body}"));
    assert_ne!(twin, run_id);
    wait_run_status(&daemon, &run_id, "archived").await;
}

#[tokio::test]
async fn reap_reclaims_a_run_merged_on_the_remote() {
    let daemon = daemon().await;
    let repo = daemon.repo_root().to_path_buf();
    let remote = remote_of(&repo);
    let run_id = run_writing(&daemon, "m.txt").await;
    remote.merge(&repo, &branch(&run_id), "--squash");

    let reaped = pdo(&daemon, &["reap", "--ttl-hours", "0"]).await;
    let out = reaped.ok();
    assert!(out.contains("reclaimed 1 run(s)"), "{out}");
    assert!(!out.contains("skipped"), "{out}");
    wait_run_status(&daemon, &run_id, "archived").await;
}
