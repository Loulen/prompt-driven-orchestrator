//! The JSON form of every type that crosses the Canal d'extension (CORE-454).
//!
//! Each case writes the type, compares it with the JSON an extension built
//! against another version would send or read, and reads it back. An
//! incompatible change (a renamed field, another tag) turns one of them red:
//! that is what the Version de contrat is for.

use pdo_extension_api::channel::*;
use pdo_extension_api::*;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};

/// `value` is exactly `wire`, and `wire` reads back as `value`.
fn both_ways<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: T, wire: Value) {
    assert_eq!(serde_json::to_value(&value).unwrap(), wire, "writes");
    assert_eq!(serde_json::from_value::<T>(wire).unwrap(), value, "reads");
}

fn alice() -> Actor {
    Actor::Identified {
        namespace: "test".into(),
        id: "alice".into(),
    }
}

fn alice_json() -> Value {
    json!({ "kind": "identified", "namespace": "test", "id": "alice" })
}

#[test]
fn the_hooks_have_stable_names_and_paths() {
    assert_eq!(Hook::Authorize.path(), "/_pdo/hook/authorize");
    assert_eq!(
        Hook::from_path("/_pdo/hook/validate_create"),
        Some(Hook::ValidateCreate)
    );
    assert_eq!(Hook::from_path("/_pdo/hook/nope"), None);
    assert_eq!(Hook::from_path("/_pdo/start"), None);
    for hook in Hook::ALL {
        assert_eq!(serde_json::to_value(hook).unwrap(), json!(hook.name()));
        assert_eq!(Hook::from_path(&hook.path()), Some(hook));
    }
}

#[test]
fn a_handshake_declares_its_hooks_and_an_older_one_declares_none() {
    let mut handshake = Handshake {
        channel: CHANNEL_VERSION,
        manifest: Manifest::new("demo", "Demo", "1.0.0"),
        ui: None,
        cli: None,
        routes: false,
        skills: Vec::new(),
        hooks: Some(HookSet::of([Hook::Authorize, Hook::OnEvent]).to_vec()),
        contract: None,
    };
    let wire = serde_json::to_value(&handshake).unwrap();
    assert_eq!(wire["hooks"], json!(["authorize", "on_event"]));
    assert_eq!(
        serde_json::from_value::<Handshake>(wire.clone()).unwrap(),
        handshake
    );
    // A kit older than the hooks sends no `hooks`: every hook is sent to it.
    let mut old = wire;
    old.as_object_mut().unwrap().remove("hooks");
    handshake.hooks = None;
    assert_eq!(serde_json::from_value::<Handshake>(old).unwrap(), handshake);
}

#[test]
fn the_requests_and_answers_of_the_hooks() {
    both_ways(
        AuthorizeRequest {
            actor: alice(),
            operation: Operation::new(ResourceKind::Run, Verb::Create).on("r1"),
        },
        json!({
            "actor": alice_json(),
            "operation": { "resource": "run", "verb": "create", "target": "r1", "projects": [] },
        }),
    );
    both_ways(
        CreateRequest {
            actor: alice(),
            entity: EntityRef::new(ResourceKind::Run, "r1"),
            data: Some(json!({ "k": "v" })),
        },
        json!({
            "actor": alice_json(),
            "entity": { "kind": "run", "id": "r1" },
            "data": { "k": "v" },
        }),
    );
    both_ways(
        CreateRequest {
            actor: alice(),
            entity: EntityRef::new(ResourceKind::extension("test", "note"), "n1"),
            data: None,
        },
        json!({ "actor": alice_json(), "entity": { "kind": "test/note", "id": "n1" } }),
    );
    both_ways(
        ValidateRequest {
            actor: alice(),
            kind: ResourceKind::Run,
            value: json!("x"),
        },
        json!({ "actor": alice_json(), "kind": "run", "value": "x" }),
    );
    both_ways(
        ValidateAnswer {
            refused: Some("no".into()),
        },
        json!({ "refused": "no" }),
    );
    both_ways(
        EventRequest {
            event: json!({ "kind": "RunCreated" }),
        },
        json!({ "event": { "kind": "RunCreated" } }),
    );
    both_ways(
        ActorRequest { actor: alice() },
        json!({ "actor": alice_json() }),
    );
    both_ways(
        DisplayAnswer {
            display: Some(ActorDisplay::new("Alice").with_avatar("/a.png")),
        },
        json!({ "display": { "name": "Alice", "avatar_url": "/a.png" } }),
    );
    both_ways(
        TextAnswer {
            text: Some("hi".into()),
        },
        json!({ "text": "hi" }),
    );
}

#[test]
fn an_authorization_reads_back_what_it_writes() {
    both_ways(Authorization::Allow, json!({ "decision": "allow" }));
    both_ways(
        Authorization::deny("no run for you")
            .saying("Ask an administrator.")
            .concealed(),
        json!({
            "decision": "deny", "reason": "no run for you",
            "sentence": "Ask an administrator.", "concealed": true,
        }),
    );
    // No sentence of its own: the generic one is shown, and reads back as none.
    let generic = Authorization::deny("because");
    let wire = serde_json::to_value(&generic).unwrap();
    assert_eq!(wire["sentence"], json!(GENERIC_REFUSAL));
    assert_eq!(
        serde_json::from_value::<Authorization>(wire).unwrap(),
        generic
    );
}

#[test]
fn an_admission_reads_back_what_it_writes() {
    both_ways(Admission::Admit, json!({ "admission": "admit" }));
    both_ways(
        Admission::refuse("sign in"),
        json!({ "admission": "refuse", "reason": "sign in" }),
    );
    both_ways(
        Admission::redirect("/ext/test/sign-in"),
        json!({ "admission": "redirect", "to": "/ext/test/sign-in" }),
    );
}

#[test]
fn the_head_of_a_request_crosses_without_its_body() {
    let (parts, ()) = axum::http::Request::builder()
        .method("POST")
        .uri("/runs?x=1")
        .header("x-who", "alice")
        .body(())
        .unwrap()
        .into_parts();
    let head = RequestHead::of(&parts);
    both_ways(
        head.clone(),
        json!({ "method": "POST", "uri": "/runs?x=1", "headers": [["x-who", "alice"]] }),
    );
    let back = head.parts().unwrap();
    assert_eq!(back.method, parts.method);
    assert_eq!(back.uri, parts.uri);
    assert_eq!(back.headers["x-who"], "alice");
    let broken = RequestHead {
        method: "not a method".into(),
        uri: "/".into(),
        headers: vec![],
    };
    assert!(broken.parts().is_none());
}

#[test]
fn the_launches_cross_both_ways() {
    let node = NodeLaunch::new("r1", "n1", 2, NodeKind::Agent, "/repo")
        .created_by(alice())
        .fired_by(TriggerProvenance::new("t1", Some(alice())))
        .in_project("p1");
    both_ways(
        node.clone(),
        json!({
            "run_id": "r1", "node_id": "n1", "iter": 2, "kind": "agent",
            "created_by": alice_json(),
            "trigger": { "id": "t1", "editor": alice_json() },
            "repository": "/repo", "project": "p1",
        }),
    );
    let session = SessionLaunch::new(SessionRef::new("pdo-mgr-r1", SessionKind::Manager))
        .started_by(alice())
        .in_projects(["p1"])
        .of_node(node);
    let wire = serde_json::to_value(&session).unwrap();
    assert_eq!(wire["session"]["id"], json!("pdo-mgr-r1"));
    assert_eq!(wire["node"]["node_id"], json!("n1"));
    assert_eq!(
        serde_json::from_value::<SessionLaunch>(wire).unwrap(),
        session
    );
    both_ways(
        TriggerRef::new("t1", "Nightly", Some(alice())),
        json!({ "id": "t1", "name": "Nightly", "last_editor": alice_json(), "project": null }),
    );
}

#[test]
fn the_git_operations_and_their_answers_cross_both_ways() {
    let operation = GitOperation::guard(alice(), "/repo", GuardRun::new("g1", Some("t1".into())))
        .in_project("p1");
    both_ways(
        operation.clone(),
        json!({
            "actor": alice_json(), "project": "p1", "url": "/repo", "kind": "guard",
            "guard": { "id": "g1", "trigger_id": "t1" },
        }),
    );
    let end = GuardEnd::of(&operation, GuardOutcome::TimedOut).unwrap();
    both_ways(
        end,
        json!({
            "guard": { "id": "g1", "trigger_id": "t1" }, "actor": alice_json(),
            "project": "p1", "outcome": "timed_out",
        }),
    );
    both_ways(
        GitEnv::new([("GIT_CONFIG_COUNT".to_string(), "1".to_string())].into())
            .labelled("alice's token"),
        json!({ "env": { "GIT_CONFIG_COUNT": "1" }, "label": "alice's token", "hint": null }),
    );
}

#[test]
fn the_bug_report_crosses_both_ways_with_its_screenshot_as_text() {
    both_ways(
        BugReportDestination::new("inbox", "Inbox").accepting_prompts(),
        json!({ "id": "inbox", "label": "Inbox", "accepts_prompts": true, "icon": null }),
    );
    let report = BugReport::new(
        "inbox",
        "It breaks",
        "text",
        BugReportFields::described("d"),
    )
    .with_screenshot(Screenshot::new(
        "image/png",
        vec![0x89, b'P', b'N', b'G', 1],
    ));
    let wire = serde_json::to_value(&report).unwrap();
    assert_eq!(wire["screenshot"]["bytes"], json!("iVBORwE="));
    assert_eq!(wire["fields"]["description"], json!("d"));
    assert_eq!(serde_json::from_value::<BugReport>(wire).unwrap(), report);
    both_ways(
        BugReportRequest {
            actor: alice(),
            report: BugReport::new("inbox", "t", "x", BugReportFields::default()),
        },
        json!({
            "actor": alice_json(),
            "report": {
                "destination": "inbox", "title": "t", "text": "x",
                "fields": {
                    "description": null, "version": null, "os": null, "harnesses": null,
                    "run": null, "pipeline": null, "prompts": null,
                },
                "screenshot": null,
            },
        }),
    );
    both_ways(
        BugReportSent::new("BUG-1", "/ext/test/bug-reports/1"),
        json!({ "reference": "BUG-1", "link": "/ext/test/bug-reports/1" }),
    );
}

#[test]
fn a_base64_screenshot_of_every_length_reads_back() {
    for len in 0..8u8 {
        let bytes: Vec<u8> = (0..len).map(|b| b.wrapping_mul(37)).collect();
        let shot = Screenshot::new("image/png", bytes);
        let wire = serde_json::to_value(&shot).unwrap();
        assert_eq!(serde_json::from_value::<Screenshot>(wire).unwrap(), shot);
    }
}
