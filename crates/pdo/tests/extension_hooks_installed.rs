//! CORE-454: every hook of the extension API, through the Canal d'extension.
//!
//! The story's main seam. Each scenario below is **one function**, played twice
//! by the macro at the end of the file: against the internal test extension
//! compiled into the daemon (`main_with`), and against the same extension
//! installed from an executable built through the kit
//! (`examples/test_extension.rs`). The assertions are the same lines, so a hook
//! that behaves differently over the channel turns the installed run red.
//!
//! The scenarios only use what a person or the CLI can reach: the daemon's
//! HTTP API and the extension's own routes, never the extension's in-process
//! `Control`. Failure and restart, which only exist for an installed extension,
//! are in `extension_installed_failure.rs`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine;
use reqwest::StatusCode;
use serde_json::{json, Value};

use crate::common::flow::{create_run, seed_solo};
use crate::common::TestDaemon;
use crate::extension_installed::{example, install, stage, staging_area};
use crate::test_extension::{Refusal, TestExtension, ACTOR_HEADER};

#[derive(Clone, Copy, Debug)]
enum Mode {
    Compiled,
    Installed,
}

/// A daemon with the test extension in `mode`, and the folder its executable
/// was installed from (kept alive for the daemon's life).
async fn daemon(mode: Mode) -> (TestDaemon, Option<tempfile::TempDir>) {
    let seed = |repo: &Path| seed_solo(repo, &[("solo", false)]);
    match mode {
        Mode::Compiled => {
            let ext = TestExtension::new(Refusal::Nothing).0;
            let daemon = TestDaemon::spawn_with_extensions(seed, ext.boxed())
                .await
                .unwrap();
            (daemon, None)
        }
        Mode::Installed => {
            let daemon = TestDaemon::spawn_with_extensions(seed, vec![])
                .await
                .unwrap();
            let area = staging_area();
            let folder = stage(area.path(), "test", "test_extension", &[]);
            let (status, body) = install(&daemon, &folder).await;
            assert_eq!(status, 201, "{body}");
            (daemon, Some(area))
        }
    }
}

fn client() -> reqwest::Client {
    reqwest::Client::new()
}

/// `method path` as the caller `actor` (the test extension identifies it),
/// with `body` if any: status and JSON body.
async fn call(
    daemon: &TestDaemon,
    method: reqwest::Method,
    path: &str,
    actor: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = client().request(method, format!("{}{path}", daemon.url()));
    if let Some(actor) = actor {
        request = request.header(ACTOR_HEADER, actor);
    }
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request.send().await.unwrap();
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

async fn get(daemon: &TestDaemon, path: &str, actor: Option<&str>) -> (StatusCode, Value) {
    call(daemon, reqwest::Method::GET, path, actor, None).await
}

async fn post(
    daemon: &TestDaemon,
    path: &str,
    actor: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    call(daemon, reqwest::Method::POST, path, actor, Some(body)).await
}

async fn put(daemon: &TestDaemon, path: &str, body: Value) -> (StatusCode, Value) {
    call(daemon, reqwest::Method::PUT, path, None, Some(body)).await
}

async fn eventually_json(
    what: &str,
    daemon: &TestDaemon,
    path: &str,
    holds: impl Fn(&Value) -> bool,
) -> Value {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let (_, value) = get(daemon, path, None).await;
        if holds(&value) {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}: {value}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

// ---- authorize -------------------------------------------------------------

/// An extension that vetoes one Operation refuses it with its reason, and lets
/// every other one through; it sees both.
async fn authorize_vetoes_one_operation_and_lets_the_others_through(mode: Mode) {
    let (daemon, _area) = daemon(mode).await;
    let (status, _) = post(
        &daemon,
        "/ext/test/refusal",
        None,
        json!({ "refuse": "project:create" }),
    )
    .await;
    assert_eq!(status, 200);

    let (status, refused) = post(&daemon, "/projects", None, json!({ "name": "Nope" })).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["error"], "operation_refused");
    assert!(
        refused["reason"].as_str().unwrap().contains("project"),
        "the extension's reason: {refused}"
    );

    let (status, created) = post(
        &daemon,
        "/settings/agent-profiles",
        None,
        json!({ "name": "Fast", "harness": "claude" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");

    let seen = eventually_json(
        "the extension to list what it was asked",
        &daemon,
        "/ext/test/operations",
        |ops| ops.as_array().is_some_and(|ops| ops.len() >= 2),
    )
    .await;
    let text = seen.to_string();
    assert!(
        text.contains("project") && text.contains("agent_profile"),
        "{text}"
    );
}

// ---- identify, display_name, on_create ---------------------------------------

/// The extension names the caller, shows its name, and stamps what it creates.
async fn identify_names_the_caller_display_name_shows_it_and_on_create_stamps(mode: Mode) {
    let (daemon, _area) = daemon(mode).await;

    let (status, me) = get(&daemon, "/actors/me", Some("alice")).await;
    assert_eq!(status, StatusCode::OK, "{me}");
    assert_eq!(
        me["actor"],
        json!({ "kind": "identified", "namespace": "test", "id": "alice" })
    );
    assert_eq!(me["display"]["name"], "Alice");
    let (_, nobody) = get(&daemon, "/actors/me", None).await;
    assert_eq!(nobody["actor"], json!({ "kind": "local_operator" }));
    assert_eq!(nobody["display"], Value::Null);

    let (status, hers) = post(
        &daemon,
        "/projects",
        Some("alice"),
        json!({ "name": "Hers" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{hers}");
    assert_eq!(hers["attributes"], json!({ "test/started_by": "alice" }));
    let (_, mine) = post(&daemon, "/projects", None, json!({ "name": "Mine" })).await;
    assert_eq!(
        mine["attributes"],
        json!({ "test/started_by": "local_operator" })
    );
    let (_, filtered) = get(&daemon, "/projects?attr.test/started_by=alice", None).await;
    assert_eq!(filtered.as_array().unwrap().len(), 1, "{filtered}");
}

// ---- validate_create ---------------------------------------------------------

/// The extension checks what a creation carries for it, before anything is
/// created, and stamps from it after.
async fn validate_create_refuses_a_value_and_on_create_stamps_from_the_accepted_one(mode: Mode) {
    let (daemon, _area) = daemon(mode).await;
    let run = |value: Value| {
        json!({
            "pipeline": "solo", "input": "go", "name": "n",
            "target_repo": daemon.target_repo(),
            "extensions": { "test": value },
        })
    };

    let (status, refused) = post(
        &daemon,
        "/runs",
        None,
        run(json!({ "note": "refuse this" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert!(
        refused
            .to_string()
            .contains("the test extension refuses note=refuse this"),
        "{refused}"
    );
    let (_, runs) = get(&daemon, "/runs", None).await;
    assert_eq!(runs, json!([]), "nothing was created");

    let (status, created) = post(&daemon, "/runs", None, run(json!({ "note": "fine" }))).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["run_id"].as_str().unwrap();
    let (_, detail) = get(&daemon, &format!("/runs/{id}"), None).await;
    assert_eq!(detail["attributes"]["test/data.note"], "fine", "{detail}");
}

// ---- on_event ----------------------------------------------------------------

/// The extension receives what the daemon broadcasts, in the order it came.
async fn on_event_receives_what_happened_in_order(mode: Mode) {
    let (daemon, _area) = daemon(mode).await;
    let mut ids = Vec::new();
    for name in ["First", "Second"] {
        let (status, project) = post(&daemon, "/projects", None, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::CREATED);
        ids.push(project["id"].as_str().unwrap().to_string());
    }
    let events = eventually_json(
        "both projects' events",
        &daemon,
        "/ext/test/events",
        |events| {
            let text = events.to_string();
            ids.iter().all(|id| text.contains(id.as_str()))
        },
    )
    .await;
    let text = events.to_string();
    assert!(
        text.find(&ids[0]).unwrap() < text.find(&ids[1]).unwrap(),
        "{text}"
    );
}

// ---- admit and identify by a token ---------------------------------------------

/// With a token required, a request nobody identified is refused, and the
/// holder of the token is identified.
async fn admit_refuses_the_unidentified_and_identify_names_the_token_holder(mode: Mode) {
    let (daemon, _area) = daemon(mode).await;
    let (status, _) = put(&daemon, "/ext/test/gate", json!({ "token": "s3cret" })).await;
    assert_eq!(status, StatusCode::OK);

    let (status, refused) = get(&daemon, "/projects", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{refused}");
    assert_eq!(refused["error"], "unauthenticated");
    assert_eq!(refused["reason"], "the test extension requires a token");

    let response = client()
        .get(format!("{}/actors/me", daemon.url()))
        .bearer_auth("s3cret")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let me: Value = response.json().await.unwrap();
    assert_eq!(me["actor"]["id"], "alice");
}

// ---- node_env, node_preamble ---------------------------------------------------

/// What the extension adds to a Node's environment and preamble reaches the
/// Node, and the launch it was asked about names the Run.
async fn node_env_and_preamble_reach_the_node(mode: Mode) {
    let (daemon, _area) = daemon(mode).await;
    let (status, _) = put(
        &daemon,
        "/ext/test/launch",
        json!({ "env": { "FIXTURE_HELLO": "monde" }, "preamble": "Ligne de fixture" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let run_id = create_run(&daemon, "solo").await;
    let launch = eventually_json(
        "the extension to be asked about the launch",
        &daemon,
        "/ext/test/launch",
        |state| state["launches"].as_array().is_some_and(|l| !l.is_empty()),
    )
    .await;
    let hooks: Vec<&str> = launch["launches"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|l| l["hook"].as_str())
        .collect();
    assert!(
        hooks.contains(&"node_env") && hooks.contains(&"node_preamble"),
        "{hooks:?}"
    );
    let first = &launch["launches"][0]["launch"];
    assert_eq!(first["run_id"], run_id.as_str());
    assert_eq!(first["node_id"], "worker");
    assert_eq!(first["kind"], "agent");

    let prompt = prompt_file(daemon.repo_root(), &run_id, "worker").expect("the prompt is written");
    let prompt = std::fs::read_to_string(prompt).unwrap();
    assert!(
        prompt.starts_with("Ligne de fixture\n\n# PDO Runtime Preamble"),
        "{prompt}"
    );
}

/// The prompt file a node's session read, under the Run's directory.
fn prompt_file(repo: &Path, run_id: &str, node: &str) -> Option<PathBuf> {
    fn walk(dir: &Path, name: &str) -> Option<PathBuf> {
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(found) = walk(&path, name) {
                    return Some(found);
                }
            } else if path.file_name().is_some_and(|f| f == name) {
                return Some(path);
            }
        }
        None
    }
    walk(
        &repo.join(".pdo/runs").join(run_id),
        &format!("{node}-iter-1.md"),
    )
}

// ---- bug reports ---------------------------------------------------------------

/// The extension offers destinations to the Actor and receives the report,
/// screenshot included.
async fn bug_report_destinations_are_offered_and_the_report_is_received(mode: Mode) {
    let (daemon, _area) = daemon(mode).await;
    let (_, offered) = get(&daemon, "/bug-report/destinations", Some("alice")).await;
    let ids: Vec<&str> = offered["destinations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["test/inbox", "test/board"], "{offered}");
    let (_, guest) = get(&daemon, "/bug-report/destinations", Some("guest")).await;
    assert_eq!(
        guest["destinations"].as_array().unwrap().len(),
        1,
        "{guest}"
    );

    let (status, sent) = post(
        &daemon,
        "/bug-report",
        Some("alice"),
        json!({
            "destination": "test/inbox",
            "text": "### Description\nThe node stays running",
            "fields": { "description": "The node stays running", "version": "PDO 2.81.0" },
            "screenshot": {
                "media_type": "image/png",
                "data": base64::engine::general_purpose::STANDARD.encode(b"\x89PNG fake"),
            },
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    assert_eq!(
        sent,
        json!({ "reference": "BUG-1", "link": "/ext/test/bug-reports/1" })
    );
    let (_, item) = get(&daemon, "/ext/test/bug-reports/1", None).await;
    assert_eq!(item["actor"], "identified:test/alice");
    assert_eq!(
        item["screenshot"]["size"], 9,
        "the bytes crossed whole: {item}"
    );
}

// ---- the manifest, as before ---------------------------------------------------

/// The extension is in the instance's index with its Ressource, in both modes.
async fn the_extension_is_known_to_the_instance(mode: Mode) {
    let (daemon, _area) = daemon(mode).await;
    let (_, catalogue) = get(&daemon, "/resources", None).await;
    assert!(
        catalogue
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["resource"] == "test/note"),
        "{catalogue}"
    );
    let _ = example; // the executable the installed mode installs
}

/// Plays `$scenario` in each mode: `<scenario>::compiled` and `::installed`.
macro_rules! in_both_modes {
    ($($scenario:ident),+ $(,)?) => {$(
        mod $scenario {
            #[tokio::test(flavor = "multi_thread")]
            async fn compiled() {
                super::$scenario(super::Mode::Compiled).await
            }
            #[tokio::test(flavor = "multi_thread")]
            async fn installed() {
                super::$scenario(super::Mode::Installed).await
            }
        }
    )+};
}

in_both_modes!(
    authorize_vetoes_one_operation_and_lets_the_others_through,
    identify_names_the_caller_display_name_shows_it_and_on_create_stamps,
    validate_create_refuses_a_value_and_on_create_stamps_from_the_accepted_one,
    on_event_receives_what_happened_in_order,
    admit_refuses_the_unidentified_and_identify_names_the_token_holder,
    node_env_and_preamble_reach_the_node,
    bug_report_destinations_are_offered_and_the_report_is_received,
    the_extension_is_known_to_the_instance,
);
