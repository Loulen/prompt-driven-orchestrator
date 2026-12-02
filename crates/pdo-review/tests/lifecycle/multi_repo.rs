//! CORE-384: the Review of a Run that writes in its primary and in a writable
//! secondary — the repositories it covers, the diff, the refs, the files and
//! the comments of each, over git in temporary repositories.

use std::path::Path;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

use crate::harness::{append_event, build_router, event_log, test_state_with_dir};
use crate::helpers::{body_string, git_in, init_test_repo};

const RUN: &str = "20261130-multi";

async fn get(app: &axum::Router, uri: &str) -> (StatusCode, String) {
    let resp = app
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    (status, body_string(resp).await)
}

async fn get_json(app: &axum::Router, uri: &str) -> serde_json::Value {
    let (status, body) = get(app, uri).await;
    assert_eq!(status, StatusCode::OK, "{uri}: {body}");
    serde_json::from_str(&body).unwrap()
}

fn head(dir: &Path) -> String {
    git_in(dir, &["rev-parse", "HEAD"])
}

/// A Run of `primary` with a writable secondary `ext` and a read-only `infra`,
/// each working tree holding one modified file: `lib.rs` in the primary,
/// `ext.rs` in the secondary's snapshot.
async fn seed(root: &Path) -> (std::sync::Arc<crate::harness::TestState>, axum::Router) {
    let primary = root.join("primary");
    let ext = root.join("ext");
    let infra = root.join("infra");
    for dir in [&primary, &ext, &infra] {
        std::fs::create_dir_all(dir).unwrap();
        init_test_repo(dir);
    }
    std::fs::write(primary.join("lib.rs"), "fn a() {}\n").unwrap();
    git_in(&primary, &["add", "lib.rs"]);
    git_in(&primary, &["commit", "-m", "lib"]);
    std::fs::write(ext.join("ext.rs"), "fn x() {}\n").unwrap();
    git_in(&ext, &["add", "ext.rs"]);
    git_in(&ext, &["commit", "-m", "ext"]);

    let state = test_state_with_dir(&primary).await;
    append_event(
        &state,
        &event_log::Event {
            id: None,
            run_id: RUN.into(),
            ts: pdo_kernel::clock::now_iso(),
            kind: event_log::EventKind::RunStarted,
            node_id: None,
            iter: None,
            payload: Some(serde_json::json!({
                "pipeline_name": "test-pipe",
                "target_repo": primary.to_string_lossy(),
                "fork_sha": head(&primary),
                "target_repos": [
                    { "repo": ext.to_string_lossy(), "alias": "ext", "sha": head(&ext) },
                    { "repo": infra.to_string_lossy(), "alias": "infra", "sha": head(&infra), "read_only": true },
                ],
                "node_defs": [],
                "edges": []
            })),
        },
    )
    .await
    .unwrap();

    let run_dir = primary.join(".pdo/runs").join(RUN);
    let worktree = run_dir.join("worktree");
    git_in(
        &primary,
        &[
            "worktree",
            "add",
            "-b",
            &format!("pdo/run-{RUN}"),
            worktree.to_str().unwrap(),
            "HEAD",
        ],
    );
    std::fs::write(worktree.join("lib.rs"), "fn a() { 1 }\n").unwrap();
    let snapshot = run_dir.join("repos/ext");
    let ext_sha = head(&ext);
    git_in(
        &ext,
        &[
            "worktree",
            "add",
            "--detach",
            snapshot.to_str().unwrap(),
            &ext_sha,
        ],
    );
    std::fs::write(snapshot.join("ext.rs"), "fn x() { 2 }\n").unwrap();
    let app = build_router(state.clone());
    (state, app)
}

#[tokio::test]
async fn the_review_covers_the_primary_and_the_writable_secondary_only() {
    let tmp = tempfile::tempdir().unwrap();
    let (_state, app) = seed(tmp.path()).await;

    let repos = get_json(&app, &format!("/runs/{RUN}/review/repos")).await;
    let list = repos["repos"].as_array().unwrap();
    assert_eq!(list.len(), 2, "{repos}");
    assert_eq!(list[0]["id"], serde_json::Value::Null);
    assert_eq!(list[0]["name"], "primary");
    assert_eq!(list[0]["role"], "primary");
    assert_eq!(list[0]["files"], 1);
    assert_eq!(list[1]["id"], "ext");
    assert_eq!(list[1]["role"], "secondary");
    assert_eq!(list[1]["files"], 1);
    assert_eq!(repos["read_only"], serde_json::json!(["infra"]));
}

#[tokio::test]
async fn each_repository_has_its_own_diff_refs_and_files() {
    let tmp = tempfile::tempdir().unwrap();
    let (_state, app) = seed(tmp.path()).await;

    let primary = get_json(&app, &format!("/runs/{RUN}/diff/structured")).await;
    let paths = |d: &serde_json::Value| -> Vec<String> {
        d["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["new_path"].as_str().unwrap_or_default().to_string())
            .collect()
    };
    assert_eq!(paths(&primary), vec!["lib.rs"]);
    let secondary = get_json(&app, &format!("/runs/{RUN}/diff/structured?repo=ext")).await;
    assert_eq!(paths(&secondary), vec!["ext.rs"]);
    assert_eq!(secondary["to_ref"], "worktree");

    let refs = get_json(&app, &format!("/runs/{RUN}/refs?repo=ext")).await;
    let ids: Vec<&str> = refs["refs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["fork", "tip", "worktree"]);
    assert_eq!(refs["default_to"], "worktree");
    assert_eq!(refs["deliveries"], serde_json::json!([]));

    let (status, body) = get(
        &app,
        &format!("/runs/{RUN}/file?repo=ext&path=ext.rs&ref=worktree"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "fn x() { 2 }\n");
    let (status, body) = get(
        &app,
        &format!("/runs/{RUN}/file?repo=ext&path=ext.rs&ref=fork"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "fn x() {}\n");
}

#[tokio::test]
async fn a_read_only_or_unknown_repository_is_not_reviewed() {
    let tmp = tempfile::tempdir().unwrap();
    let (_state, app) = seed(tmp.path()).await;
    for uri in [
        format!("/runs/{RUN}/diff/structured?repo=infra"),
        format!("/runs/{RUN}/refs?repo=infra"),
        format!("/runs/{RUN}/file?repo=infra&path=README.md"),
        format!("/runs/{RUN}/review/comments?repo=ghost&from=fork"),
    ] {
        let (status, body) = get(&app, &uri).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}: {body}");
        assert!(body.contains("not a writable repository"), "{uri}: {body}");
    }
}

#[tokio::test]
async fn a_comment_stays_anchored_in_its_repository_and_an_old_one_in_the_primary() {
    let tmp = tempfile::tempdir().unwrap();
    let (state, app) = seed(tmp.path()).await;
    let primary_sha = head(&tmp.path().join("primary"));
    let ext_sha = head(&tmp.path().join("ext"));
    for (id, repo, path, sha) in [
        ("rc-001", None, "lib.rs", &primary_sha),
        ("rc-002", Some("ext"), "ext.rs", &ext_sha),
    ] {
        let mut payload = serde_json::json!({
            "id": id, "path": path, "side": "new", "line": 1,
            "from_sha": sha, "to_sha": sha,
            "from_ref": "fork", "to_ref": "worktree", "text": "Why?",
            "author": "user", "sent_at": pdo_kernel::clock::now_iso(),
        });
        if let Some(repo) = repo {
            payload["repo"] = repo.into();
        }
        append_event(
            &state,
            &event_log::Event {
                id: None,
                run_id: RUN.into(),
                ts: pdo_kernel::clock::now_iso(),
                kind: event_log::EventKind::ReviewCommentSent,
                node_id: None,
                iter: None,
                payload: Some(payload),
            },
        )
        .await
        .unwrap();
    }

    // Reloaded: each comment keeps its repository; the old shape reads as the primary.
    let all = get_json(&app, &format!("/runs/{RUN}/review/comments")).await;
    let comments = all["comments"].as_array().unwrap();
    assert!(comments[0].get("repo").is_none());
    assert_eq!(comments[1]["repo"], "ext");

    // Re-mapped onto the secondary's pair: only its own comment is mapped.
    let mapped = get_json(
        &app,
        &format!("/runs/{RUN}/review/comments?repo=ext&from=fork&to=worktree"),
    )
    .await;
    let comments = mapped["comments"].as_array().unwrap();
    assert!(comments[0].get("outdated").is_none(), "{mapped}");
    // Its line changed in the snapshot since it was written: outdated there.
    assert_eq!(comments[1]["outdated"], true, "{mapped}");

    let repos = get_json(&app, &format!("/runs/{RUN}/review/repos")).await;
    assert_eq!(repos["repos"][0]["comments"], 1);
    assert_eq!(repos["repos"][1]["comments"], 1);
}
