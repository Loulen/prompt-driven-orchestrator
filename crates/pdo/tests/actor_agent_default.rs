//! Layer 4 (ADR-0080) — the Défaut d'un Acteur (CORE-381, ADR
//! draft-le-defaut-d-un-acteur) at the daemon's HTTP seam, with the test
//! extension identifying Actors by its header:
//!
//! - `GET` / `PUT /actors/me/agent-default`: each Actor reads the profile it
//!   chose, never another's; an unknown profile is refused;
//! - a Run's node launches on its Créateur's Défaut when neither the Run nor
//!   its Projet names a profile, and freezes the tier `actor`; the Projet,
//!   then the Run, win over it; a deleted profile falls to the next tier;
//! - a fired Run takes the Défaut of the Trigger's Dernier éditeur.

use pdo::extension_api::Actor;
use reqwest::StatusCode;
use serde_json::{json, Value};

use crate::common::flow::seed_solo;
use crate::common::TestDaemon;
use crate::test_extension::{Refusal, TestExtension, ACTOR_HEADER};

async fn daemon() -> TestDaemon {
    let (ext, _control) = TestExtension::new(Refusal::Nothing);
    TestDaemon::spawn_configured(
        |repo| seed_solo(repo, &[("solo", false)]),
        move |root, config| {
            config.sandbox_home_override = Some(root.join("home"));
            pdo::compose(config, ext.boxed(), None).unwrap();
        },
    )
    .await
    .unwrap()
}

fn alice() -> Actor {
    Actor::Identified {
        namespace: "test".into(),
        id: "alice".into(),
    }
}

async fn call(
    daemon: &TestDaemon,
    method: reqwest::Method,
    path: &str,
    actor: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = reqwest::Client::new()
        .request(method, format!("{}{path}", daemon.url()))
        .header(ACTOR_HEADER, actor);
    if let Some(body) = body {
        request = request.json(&body);
    }
    let resp = request.send().await.unwrap();
    let status = resp.status();
    (status, resp.json().await.unwrap_or(Value::Null))
}

/// A named profile of the instance; its id.
async fn profile(daemon: &TestDaemon, name: &str, model: &str, effort: &str) -> String {
    let (status, created) = call(
        daemon,
        reqwest::Method::POST,
        "/settings/agent-profiles",
        "alice",
        Some(json!({ "name": name, "harness": "claude", "model": model, "effort": effort })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    created["id"].as_str().unwrap().to_string()
}

async fn choose(daemon: &TestDaemon, actor: &str, profile_id: Option<&str>) -> (StatusCode, Value) {
    call(
        daemon,
        reqwest::Method::PUT,
        "/actors/me/agent-default",
        actor,
        Some(json!({ "profile_id": profile_id })),
    )
    .await
}

async fn run_as(daemon: &TestDaemon, actor: &str, extra: Value) -> String {
    let mut body = json!({
        "pipeline": "solo",
        "input": "go",
        "target_repo": daemon.target_repo(),
    });
    body.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let (status, created) = call(daemon, reqwest::Method::POST, "/runs", actor, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    created["run_id"].as_str().unwrap().to_string()
}

/// The worker's `NodeStarted` payload, once it started.
async fn started(daemon: &TestDaemon, run_id: &str) -> Value {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let events = daemon.get_json(&format!("/runs/{run_id}/events")).await;
        if let Some(payload) = events.as_array().and_then(|events| {
            events
                .iter()
                .find(|e| e["kind"] == "node_started" && e["node_id"] == "worker")
                .map(|e| e["payload"].clone())
        }) {
            return payload;
        }
        assert!(std::time::Instant::now() < deadline, "worker never started");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn each_actor_keeps_its_own_default_and_an_unknown_profile_is_refused() {
    let daemon = daemon().await;
    let cheap = profile(&daemon, "cheap", "claude-haiku-5-5", "high").await;
    let me = "/actors/me/agent-default";
    let (status, body) = call(&daemon, reqwest::Method::GET, me, "alice", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "profile_id": null }));

    let (status, kept) = choose(&daemon, "alice", Some(&cheap)).await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    assert_eq!(kept, json!({ "profile_id": cheap }));
    let (_, read) = call(&daemon, reqwest::Method::GET, me, "alice", None).await;
    assert_eq!(read, kept);
    let (_, bob) = call(&daemon, reqwest::Method::GET, me, "bob", None).await;
    assert_eq!(bob, json!({ "profile_id": null }));

    let (status, refused) = choose(&daemon, "alice", Some("nope")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (_, read) = call(&daemon, reqwest::Method::GET, me, "alice", None).await;
    assert_eq!(read, kept, "a refused write leaves the stored one");

    let (status, cleared) = choose(&daemon, "alice", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cleared, json!({ "profile_id": null }));
}

#[tokio::test]
async fn a_run_launches_on_its_creators_default_below_the_project_and_the_run() {
    let daemon = daemon().await;
    let cheap = profile(&daemon, "cheap", "claude-haiku-5-5", "high").await;
    let all = profile(&daemon, "all_purpose", "opus", "medium").await;

    // Without a Défaut: today's behaviour, the instance's floor.
    let run = run_as(&daemon, "alice", json!({})).await;
    let payload = started(&daemon, &run).await;
    assert_eq!(payload["agent_tier"], "default", "{payload}");

    // Alice's Défaut, a Projet without profile: the tier Acteur.
    assert_eq!(
        choose(&daemon, "alice", Some(&cheap)).await.0,
        StatusCode::OK
    );
    let run = run_as(&daemon, "alice", json!({})).await;
    let payload = started(&daemon, &run).await;
    assert_eq!(payload["agent_tier"], "actor", "{payload}");
    assert_eq!(payload["agent_profile_id"], json!(cheap));
    assert_eq!(payload["model"], "claude-haiku-5-5");
    assert_eq!(payload["effort"], "high");
    let detail = daemon.get_json(&format!("/runs/{run}")).await;
    assert_eq!(
        detail["nodes"]["worker"]["agent"]["tier"], "actor",
        "{detail}"
    );
    // Bob has no Défaut: his Run is not on Alice's.
    let run = run_as(&daemon, "bob", json!({})).await;
    assert_eq!(started(&daemon, &run).await["agent_tier"], "default");

    // A profile chosen for one Run: that Run takes it, the next inherits again.
    let run = run_as(
        &daemon,
        "alice",
        json!({ "agent_choice": { "mode": "profile", "profile_id": all } }),
    )
    .await;
    assert_eq!(started(&daemon, &run).await["agent_tier"], "run");
    let run = run_as(&daemon, "alice", json!({})).await;
    assert_eq!(started(&daemon, &run).await["agent_tier"], "actor");

    // The Projet names a profile: it wins over the Défaut.
    let (status, project) = call(
        &daemon,
        reqwest::Method::POST,
        "/projects",
        "alice",
        Some(json!({ "name": "Product" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{project}");
    let project = project["id"].as_str().unwrap().to_string();
    let (status, _) = call(
        &daemon,
        reqwest::Method::POST,
        &format!("/projects/{project}/members"),
        "alice",
        Some(json!({ "path": daemon.target_repo() })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = call(
        &daemon,
        reqwest::Method::PATCH,
        &format!("/projects/{project}"),
        "alice",
        Some(json!({ "agent_choice": { "mode": "profile", "profile_id": all } })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let run = run_as(&daemon, "alice", json!({ "project_id": project })).await;
    let payload = started(&daemon, &run).await;
    assert_eq!(payload["agent_tier"], "project", "{payload}");
    assert_eq!(payload["model"], "opus");
}

#[tokio::test]
async fn a_deleted_default_falls_to_the_instance_and_a_fired_run_takes_its_last_editors() {
    let daemon = daemon().await;
    let cheap = profile(&daemon, "cheap", "claude-haiku-5-5", "high").await;
    let gone = profile(&daemon, "gone", "sonnet", "low").await;

    // Bob's Défaut deleted: the reference stays, the resolution continues.
    assert_eq!(choose(&daemon, "bob", Some(&gone)).await.0, StatusCode::OK);
    let (status, _) = call(
        &daemon,
        reqwest::Method::DELETE,
        &format!("/settings/agent-profiles/{gone}"),
        "alice",
        None,
    )
    .await;
    assert!(status.is_success(), "{status}");
    let (_, kept) = call(
        &daemon,
        reqwest::Method::GET,
        "/actors/me/agent-default",
        "bob",
        None,
    )
    .await;
    assert_eq!(kept, json!({ "profile_id": gone }));
    let run = run_as(&daemon, "bob", json!({})).await;
    assert_eq!(started(&daemon, &run).await["agent_tier"], "default");

    // Alice edits the Trigger last; Bob fires it: Alice's Défaut applies.
    assert_eq!(
        choose(&daemon, "alice", Some(&cheap)).await.0,
        StatusCode::OK
    );
    let (status, trigger) = call(
        &daemon,
        reqwest::Method::POST,
        "/triggers",
        "alice",
        Some(json!({
            "name": "nightly",
            "pipeline_id": "solo",
            "cron": "0 3 * * *",
            "input_template": "go",
            "target_repo": daemon.target_repo(),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{trigger}");
    assert_eq!(trigger["last_editor"], json!(alice()));
    let (status, fired) = call(
        &daemon,
        reqwest::Method::POST,
        &format!("/triggers/{}/fire", trigger["id"].as_str().unwrap()),
        "bob",
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{fired}");
    let payload = started(&daemon, fired["run_id"].as_str().unwrap()).await;
    assert_eq!(payload["agent_tier"], "actor", "{payload}");
    assert_eq!(payload["agent_profile_id"], json!(cheap));
}
