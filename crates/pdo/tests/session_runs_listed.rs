//! What enumerates the Runs leaves the sessions out unless asked for them, on
//! a real daemon with the test extension:
//!
//! - `GET /runs` and `pdo run list` show them with `sessions=shown|only`
//!   (`--sessions`), each with what opened it;
//! - the Stats give their cost apart, and count them in no figure of a
//!   Pipeline;
//! - the place one takes counts, as a Run's does;
//! - an ended one is archived, then deleted, by who may forget its session.

use std::process::Command;
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::TestDaemon;
use crate::hosted_sessions::{daemon, delete_as, env_of, get_as, in_path, open_as, post_as};
use crate::provided_runner::wait_for;
use crate::test_extension::Refusal;

const SPRINT: &str = "#/ext/test/boards/1";
const WINDOW: &str = "from=1970-01-01T00:00:00Z&to=2100-01-01T00:00:00Z&bucket=day";

/// The ids `path` lists for alice.
async fn listed(daemon: &TestDaemon, path: &str) -> Vec<String> {
    let (status, runs) = get_as(&daemon.url(), path, "alice").await;
    assert_eq!(status, 200, "{path}: {runs}");
    let runs = runs.as_array().unwrap();
    runs.iter()
        .map(|run| run["run_id"].as_str().unwrap().to_string())
        .collect()
}

/// The session `key` of alice, opened from the board « Sprint »: its Run.
async fn opened(daemon: &TestDaemon, envs: &std::path::Path, key: &str) -> String {
    let mut body = in_path(key, "agent", envs);
    body["title"] = json!("Plan the sprint");
    body["origin"] = json!({ "kind": "Board", "name": "Sprint", "link": SPRINT });
    let (status, session) = open_as(&daemon.url(), "alice", body).await;
    assert_eq!(status, 201, "{session}");
    env_of(envs, session["id"].as_str().unwrap()).await;
    session["run_id"].as_str().unwrap().to_string()
}

/// `pdo <args>` out of any node session: its output, once it succeeded.
async fn pdo(daemon: &TestDaemon, args: &'static [&'static str]) -> String {
    let url = daemon.url();
    let output = tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_pdo"));
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("PDO_") {
                cmd.env_remove(key);
            }
        }
        cmd.args(args).env("PDO_DAEMON_URL", url).output().unwrap()
    })
    .await
    .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[tokio::test]
async fn the_list_and_the_cli_show_the_sessions_only_when_asked() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    let session = opened(&daemon, envs.path(), "k").await;

    for path in ["/runs", "/runs?archived=include", "/runs?sessions=hidden"] {
        assert!(listed(&daemon, path).await.is_empty(), "{path}");
    }
    for path in ["/runs?sessions=shown", "/runs?sessions=only"] {
        assert_eq!(
            listed(&daemon, path).await,
            std::slice::from_ref(&session),
            "{path}"
        );
    }
    let (status, refused) = get_as(&daemon.url(), "/runs?sessions=all", "alice").await;
    assert_eq!(status, 400, "{refused}");

    let runs = daemon.get_json("/runs?sessions=shown").await;
    assert_eq!(runs[0]["name"], "Plan the sprint", "{runs:#}");
    let opener = json!({
        "extension": "test", "kind": "Board", "name": "Sprint", "link": SPRINT
    });
    assert_eq!(runs[0]["session"], opener, "{runs:#}");
    let run = daemon.get_json(&format!("/runs/{session}")).await;
    assert_eq!(run["session"], opener, "{run:#}");

    assert_eq!(pdo(&daemon, &["run", "list"]).await, "");
    let line = format!("{session}\trunning\tBoard · Sprint\tPlan the sprint\n");
    assert_eq!(pdo(&daemon, &["run", "list", "--sessions"]).await, line);
    assert_eq!(
        pdo(&daemon, &["run", "list", "--sessions=only"]).await,
        line
    );
}

#[tokio::test]
async fn an_opener_that_is_no_label_or_no_deep_link_is_refused() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    for (field, value) in [
        ("title", json!(" ")),
        ("origin", json!({ "kind": "" })),
        (
            "origin",
            json!({ "kind": "Board", "link": "https://example.org" }),
        ),
    ] {
        let mut body = in_path("k", "agent", envs.path());
        body[field] = value.clone();
        let (status, refused) = open_as(&daemon.url(), "alice", body).await;
        assert_eq!(status, 400, "{field} {value}: {refused}");
    }
}

#[tokio::test]
async fn the_stats_give_its_cost_apart_and_count_it_nowhere_else() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    opened(&daemon, envs.path(), "k").await;

    let read = |section: &'static str, who: &'static str| {
        let url = daemon.url();
        async move {
            let path = format!("/stats/{section}?{WINDOW}");
            let (status, stats) = get_as(&url, &path, who).await;
            assert_eq!(status, 200, "{stats}");
            stats
        }
    };
    let cost = read("cost", "alice").await;
    assert_eq!(cost["total"]["executions"], 0, "{cost:#}");
    for axis in ["by_period", "by_pipeline", "by_project", "by_model"] {
        assert_eq!(cost[axis], json!([]), "{axis}");
    }
    let sessions = &cost["sessions"];
    assert_eq!(sessions["total"]["executions"], 1, "{sessions:#}");
    assert_eq!(sessions["by_opener"][0]["kind"], "Board", "{sessions:#}");
    let origin = &sessions["by_opener"][0]["origins"][0];
    assert_eq!(origin["name"], "Sprint", "{sessions:#}");
    assert_eq!(origin["link"], SPRINT, "{sessions:#}");

    let overview = read("overview", "alice").await;
    let counted = |series: &str| -> i64 {
        let rows = overview[series].as_array().unwrap();
        rows.iter().map(|r| r["count"].as_i64().unwrap()).sum()
    };
    assert_eq!((counted("runs"), counted("errors")), (0, 0), "{overview:#}");
    assert_eq!(overview["sessions_by_pipeline"], json!([]), "{overview:#}");
    let performance = read("performance", "alice").await;
    assert!(!performance.to_string().contains("__session__"));

    // Who may not read the session reads nothing of its cost.
    control.set(Refusal::parse("session:read~bob").unwrap());
    let cost = read("cost", "bob").await;
    assert_eq!(cost["sessions"]["total"]["executions"], 0, "{cost:#}");
}

#[tokio::test]
async fn an_ended_one_is_archived_then_deleted_by_who_may_forget_it() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let url = daemon.url();
    let session = opened(&daemon, envs.path(), "k").await;
    let commands = format!("/runs/{session}/commands");
    let archive = || Some(json!({ "kind": "cleanup_run" }));

    let (status, refused) = post_as(&url, &commands, "alice", archive()).await;
    assert_eq!(status, 409, "alive: {refused}");

    delete_as(&url, "/ext/test/sessions/k", "alice").await;
    wait_for(
        &daemon,
        &session,
        "its Run to end",
        Duration::from_secs(10),
        |run| run["status"] == "halted",
    )
    .await;
    control.set(Refusal::parse("session:forget~bob").unwrap());
    let (status, refused) = post_as(&url, &commands, "bob", archive()).await;
    assert_eq!(status, 403, "{refused}");
    let (status, archived) = post_as(&url, &commands, "alice", archive()).await;
    assert!(status < 300, "{status} {archived}");
    wait_for(
        &daemon,
        &session,
        "its Run to be archived",
        Duration::from_secs(20),
        |run| run["status"] == "archived",
    )
    .await;

    // Archived, it stays a session: listed as one, read by who may read it.
    assert!(listed(&daemon, "/runs?archived=only").await.is_empty());
    let only = "/runs?archived=only&sessions=only";
    assert_eq!(listed(&daemon, only).await, std::slice::from_ref(&session));
    let (status, gone) = get_as(&url, "/ext/test/sessions/k", "alice").await;
    assert_eq!(status, 404, "its key is free again: {gone}");
    control.set(Refusal::parse("session:read~bob").unwrap());
    let (status, _) = get_as(&url, &format!("/runs/{session}"), "bob").await;
    assert_eq!(status, 403);

    let (status, body) = delete_as(&url, &format!("/runs/{session}"), "alice").await;
    assert!(status < 300, "{status} {body}");
    assert!(listed(&daemon, only).await.is_empty());
    let (status, _) = get_as(&url, &format!("/runs/{session}"), "alice").await;
    assert_eq!(status, 404);
}

/// The place a session takes is a Run's: the gauge counts it, listed or not.
#[tokio::test]
async fn the_place_it_takes_is_counted() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    let before = daemon.get_json("/sessions").await;
    opened(&daemon, envs.path(), "k").await;
    let after = daemon.get_json("/sessions").await;
    let live = |sessions: &Value| sessions["live"].as_i64();
    assert_eq!(
        live(&after),
        live(&before).map(|n| n + 1),
        "{before:#} then {after:#}"
    );
}
