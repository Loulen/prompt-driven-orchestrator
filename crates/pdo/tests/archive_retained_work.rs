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

    // `retry_all` archives the Run first: it is refused too, unless it is told to force.
    let retry = json!({ "kind": "retry_all" });
    let (code, refusal) = post_json(&daemon, &format!("/runs/{run_id}/commands"), retry).await;
    assert_eq!(code, 409, "{refusal}");
    assert_eq!(refusal["error"], "work_not_retained", "{refusal}");
    assert!(tree.join("notes.txt").exists());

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
