//! Writing the guard of a Trigger, against the real daemon with the test
//! extension refusing `trigger` × `write_guard`: refused through the API and
//! the CLI with the extension's sentence, for a creation, a change, a removal
//! and a try, while the rest of the Trigger stays editable; and the journal
//! says who wrote, changed, removed and tried a guard.

use std::process::Command;

use pdo::extension_api::Extension;
use serde_json::{json, Value};

use crate::common::{flow, TestDaemon};
use crate::test_extension::{sentence, Control, Refusal, TestExtension};
use pdo::extension_api::{Operation, ResourceKind, Verb};

const GUARD: &str = "test -f go &&\n  echo \"a  b\"";

async fn daemon() -> (TestDaemon, Control) {
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let extensions: Vec<Box<dyn Extension>> = vec![Box::new(ext)];
    let seed = |repo: &std::path::Path| flow::seed_solo(repo, &[("solo", false)]);
    let daemon = TestDaemon::spawn_with_extensions(seed, extensions)
        .await
        .unwrap();
    (daemon, control)
}

/// `method path` as `alice`, with `body`.
async fn call(daemon: &TestDaemon, method: &str, path: &str, body: Value) -> (u16, Value) {
    let method = method.parse().unwrap();
    let resp = reqwest::Client::new()
        .request(method, format!("{}{path}", daemon.url()))
        .header("x-pdo-test-actor", "alice")
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

fn trigger(daemon: &TestDaemon, guard: Option<&str>) -> Value {
    json!({
        "name": "nightly", "pipeline_id": "solo", "cron": "0 3 * * *",
        "input_template": "go", "target_repo": daemon.target_repo(),
        "guard_command": guard,
    })
}

async fn pdo(daemon: &TestDaemon, args: &[&str]) -> (i32, String) {
    let url = daemon.url();
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_pdo"));
        cmd.args(&args);
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("PDO_") {
                cmd.env_remove(key);
            }
        }
        let out = cmd.env("PDO_DAEMON_URL", &url).output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        (out.status.code().unwrap_or(-1), stderr)
    })
    .await
    .unwrap()
}

fn refuse_guards(control: &Control) -> String {
    control.set(Refusal::parse("trigger:write_guard").unwrap());
    let verb = Verb::Action("write_guard".into());
    sentence(&Operation::new(ResourceKind::Trigger, verb))
}

#[tokio::test]
async fn who_may_not_write_guards_still_edits_a_trigger_that_has_one() {
    let (daemon, control) = daemon().await;
    let (status, made) = call(&daemon, "POST", "/triggers", trigger(&daemon, Some(GUARD))).await;
    assert_eq!(status, 201, "{made}");
    let path = format!("/triggers/{}", made["id"].as_str().unwrap());
    let sentence = refuse_guards(&control);

    let test = json!({ "guard_command": "true", "target_repo": daemon.target_repo() });
    for (method, path, body) in [
        ("POST", "/triggers", trigger(&daemon, Some("exit 0"))),
        ("PATCH", &path, json!({ "guard_command": "exit 0" })),
        ("PATCH", &path, json!({ "guard_command": "" })),
        ("POST", "/triggers/guard/test", test),
    ] {
        let (status, refused) = call(&daemon, method, path, body.clone()).await;
        assert_eq!(status, 403, "{method} {path} {body}: {refused}");
        assert_eq!(refused["sentence"], json!(sentence), "{refused}");
        let reason = refused["reason"].as_str().unwrap();
        assert!(reason.contains("write_guard"), "{refused}");
    }

    // The rest of the Trigger is edited, its guard sent back or not.
    for body in [
        json!({ "name": "weekly", "cron": "0 4 * * 1" }),
        json!({ "name": "monthly", "guard_command": GUARD }),
    ] {
        let (status, edited) = call(&daemon, "PATCH", &path, body.clone()).await;
        assert_eq!(status, 200, "{edited}");
        assert_eq!(edited["name"], body["name"]);
        assert_eq!(edited["guard_command"], GUARD);
    }
    let (status, made) = call(&daemon, "POST", "/triggers", trigger(&daemon, None)).await;
    assert_eq!(status, 201, "{made}");
}

#[tokio::test]
async fn the_cli_says_the_extensions_sentence_for_each_guard_it_may_not_write() {
    let (daemon, control) = daemon().await;
    let (_, made) = call(&daemon, "POST", "/triggers", trigger(&daemon, Some(GUARD))).await;
    let id = made["id"].as_str().unwrap();
    let sentence = refuse_guards(&control);
    let repo = daemon.target_repo();

    let create = [
        "trigger",
        "create",
        "other",
        "--pipeline",
        "solo",
        "--cron",
        "0 3 * * *",
        "--input",
        "go",
        "--repo",
        &repo,
    ];
    let guarded: Vec<&str> = create.iter().copied().chain(["--guard", "true"]).collect();
    for args in [
        guarded.as_slice(),
        &["trigger", "update", id, "--guard", "exit 0"],
        &["trigger", "update", id, "--clear-guard"],
        &["trigger", "test-guard", "--guard", "true", "--repo", &repo],
    ] {
        let (code, stderr) = pdo(&daemon, args).await;
        assert_eq!(code, 1, "{args:?}: {stderr}");
        assert!(stderr.contains(&sentence), "{args:?}: {stderr}");
    }
    for args in [
        create.as_slice(),
        &["trigger", "update", id, "--cron", "0 5 * * *"],
    ] {
        let (code, stderr) = pdo(&daemon, args).await;
        assert_eq!(code, 0, "{args:?}: {stderr}");
    }
}

#[tokio::test]
async fn a_trigger_with_a_guard_keeps_its_repository_for_who_may_not_write_it() {
    let (daemon, control) = daemon().await;
    let (_, guarded) = call(&daemon, "POST", "/triggers", trigger(&daemon, Some(GUARD))).await;
    let (_, plain) = call(&daemon, "POST", "/triggers", trigger(&daemon, None)).await;
    let id = guarded["id"].as_str().unwrap();
    let path = format!("/triggers/{id}");
    let other = tempfile::tempdir().unwrap();
    flow::git_init(other.path()).unwrap();
    let elsewhere = other.path().to_str().unwrap();
    let sentence = refuse_guards(&control);

    let moved = json!({ "name": "moved", "target_repo": elsewhere });
    let (status, refused) = call(&daemon, "PATCH", &path, moved.clone()).await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["sentence"], json!(sentence), "{refused}");
    let reason = refused["reason"].as_str().unwrap();
    assert!(reason.contains("write_guard"), "{refused}");
    let (code, stderr) = pdo(&daemon, &["trigger", "update", id, "--repo", elsewhere]).await;
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains(&sentence), "{stderr}");
    let (_, kept) = call(&daemon, "GET", &path, Value::Null).await;
    for field in ["name", "target_repo", "guard_command"] {
        assert_eq!(kept[field], guarded[field], "{kept}");
    }

    // The same repository with another change, or no guard: nothing to ask.
    let same = json!({ "name": "renamed", "target_repo": daemon.target_repo() });
    let (status, edited) = call(&daemon, "PATCH", &path, same).await;
    assert_eq!(status, 200, "{edited}");
    let path = format!("/triggers/{}", plain["id"].as_str().unwrap());
    let (status, edited) = call(&daemon, "PATCH", &path, moved).await;
    assert_eq!(status, 200, "{edited}");
    assert_eq!(edited["target_repo"], json!(elsewhere));
}

#[tokio::test]
async fn the_cli_tries_a_guard_in_the_project_it_names() {
    let (daemon, control) = daemon().await;
    control.set(Refusal::parse("trigger:write_guard@").unwrap());
    let repo = daemon.target_repo();
    let test = ["trigger", "test-guard", "--guard", "true", "--repo", &repo];
    let (code, stderr) = pdo(&daemon, &test).await;
    assert_eq!(code, 1, "outside every Project: {stderr}");
    let in_project: Vec<&str> = test.iter().copied().chain(["--project", "p1"]).collect();
    let (code, stderr) = pdo(&daemon, &in_project).await;
    assert_eq!(code, 0, "in the Project: {stderr}");
}

#[tokio::test]
async fn the_journal_says_who_wrote_and_tried_a_guard() {
    let (daemon, _control) = daemon().await;
    let (_, made) = call(
        &daemon,
        "POST",
        "/triggers",
        trigger(&daemon, Some("exit 0")),
    )
    .await;
    let path = format!("/triggers/{}", made["id"].as_str().unwrap());
    for guard in ["exit 1", ""] {
        let edit = json!({ "guard_command": guard });
        assert_eq!(call(&daemon, "PATCH", &path, edit).await.0, 200);
    }
    let test = json!({ "guard_command": "true", "target_repo": daemon.target_repo() });
    assert_eq!(
        call(&daemon, "POST", "/triggers/guard/test", test).await.0,
        200
    );

    let (_, rows) = call(&daemon, "GET", "/audit", Value::Null).await;
    let guards: Vec<(&str, &str, &Value)> = rows
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["action"].as_str().unwrap().starts_with("trigger.guard"))
        .map(|row| {
            (
                row["action"].as_str().unwrap(),
                row["actor_display"]["name"].as_str().unwrap(),
                &row["after"]["guard_command"],
            )
        })
        .collect();
    assert_eq!(
        guards,
        [
            ("trigger.guard_tested", "Alice", &json!("true")),
            ("trigger.guard_removed", "Alice", &Value::Null),
            ("trigger.guard_changed", "Alice", &json!("exit 1")),
            ("trigger.guard_set", "Alice", &json!("exit 0")),
        ]
    );
}
