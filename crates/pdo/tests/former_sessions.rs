//! CORE-748: the first start of a daemon over the home of an earlier version,
//! which held its sessions outside any Run. Its open sessions and its Agent de
//! support are stopped, and nothing else is: the sessions of the Runs, of a
//! person and of another daemon live on. What is left relaunches as a Run.

use std::path::Path;

use serde_json::{json, Value};

use crate::hosted_sessions::{
    call_as, get_as, in_path, open_as, post_as, serve_on, session_when, tmux, tmux_has,
};

const WAITS: &str = "pdo-hosted-4f2a90c1d7e3";
const SUPPORT: &str = "pdo-support-operator";

/// The `session.json` of a session the version 2.149.0 held, waiting for an
/// answer in `folder`.
fn former_record(id: &str, key: &str, folder: &Path) -> Value {
    json!({
        "id": id,
        "extension": "test",
        "key": key,
        "kind": "agent",
        "state": "awaiting_user",
        "cwd": folder,
        "folder": { "kind": "path", "path": folder },
        "config": { "model": "m1", "prompt": "Bonjour" },
        "project": null,
        "started_by": { "kind": "identified", "namespace": "test", "id": "alice" },
        "created_at": "2026-12-30T10:00:00.000Z",
        "updated_at": "2026-12-30T10:05:00.000Z",
        "wait_message": "Which DB?",
        "terminal_zoom": 150,
        "conversation_id": "0b6f5f6e-3f0c-4a51-9a50-3d3b6d1f2c11",
        "harness": "claude",
        "journal": [{ "at": "2026-12-30T10:00:00.000Z", "kind": "opened" }]
    })
}

fn open_in_tmux(socket: &str, name: &str) {
    let opened = tmux(socket, &["new-session", "-d", "-s", name, "sleep 600"]);
    assert!(opened.status.success(), "{opened:?}");
}

/// A tmux server of this test, stopped with it.
struct Server(String);

impl Drop for Server {
    fn drop(&mut self) {
        tmux(&self.0, &["kill-server"]);
    }
}

#[tokio::test]
async fn the_first_start_after_the_update_stops_what_ran_outside_a_run_and_nothing_else() {
    let root = tempfile::tempdir().unwrap();
    let envs = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let (first, _) = serve_on(root.path(), 0, envs.path()).await;
    let port = first.addr.port();
    let url = format!("http://{}", first.addr);
    let socket = pdo_session::domain::names::tmux_socket_name(port);
    let _server = Server(socket.clone());
    let (status, kept) = open_as(&url, "alice", in_path("kept", "agent", work.path())).await;
    assert_eq!(status, 201, "{kept}");
    let kept = session_when(&url, "kept", |s| s["state"] == "running").await;
    let in_a_run = kept["id"].as_str().unwrap().to_string();
    let shell = format!("pdo-shell-{}", kept["run_id"].as_str().unwrap());
    first.task.abort();
    let _ = first.task.await;

    // What the earlier version left: a session, an agent, an orphan folder.
    let pdo = root.path().join("home/.pdo");
    let (held, orphan) = (pdo.join("hosted").join(WAITS), "pdo-hosted-000000000001");
    std::fs::create_dir_all(held.join("live")).unwrap();
    std::fs::write(held.join("live/plan.md"), "# Plan").unwrap();
    let record = former_record(WAITS, "old", work.path());
    std::fs::write(held.join("session.json"), record.to_string()).unwrap();
    std::fs::create_dir_all(pdo.join("hosted").join(orphan)).unwrap();
    let agent = pdo.join("support").join(SUPPORT);
    std::fs::create_dir_all(&agent).unwrap();
    std::fs::write(agent.join("AGENTS.md"), "x").unwrap();
    let choice = json!({ "mode": "custom", "harness": "claude", "model": "opus" });
    std::fs::write(
        agent.join(".support.json"),
        json!({ "last_choice": choice }).to_string(),
    )
    .unwrap();
    for name in [WAITS, SUPPORT, &shell, "a-person"] {
        open_in_tmux(&socket, name);
    }
    let other = Server(format!("{socket}-other"));
    open_in_tmux(&other.0, WAITS);

    let (second, control) = serve_on(root.path(), port, envs.path()).await;
    let url = format!("http://{}", second.addr);
    for gone in [WAITS, SUPPORT] {
        assert!(!tmux_has(&socket, gone), "{gone} is stopped");
    }
    for left in [&in_a_run, &shell, "a-person"] {
        assert!(tmux_has(&socket, left), "{left} lives on");
    }
    assert!(tmux_has(&other.0, WAITS), "another daemon's");
    assert!(!pdo.join("hosted").join(orphan).exists());
    assert!(!agent.join("AGENTS.md").exists());

    let old = session_when(&url, "old", |s| s["state"] == "ended").await;
    assert_eq!(old["id"], WAITS);
    assert_eq!(old["end_reason"], "terminated");
    assert_eq!(old["config"], record["config"]);
    assert_eq!(old["terminal_zoom"], 150);
    assert_eq!(old["started_by"]["id"], "alice");
    let told = control.events();
    let ended = told
        .iter()
        .any(|e| e["type"] == "hosted_session_changed" && e["session"]["id"] == WAITS);
    assert!(ended, "{told:#?}");
    let live = format!("/sessions/{WAITS}/live");
    let (status, artifacts) = get_as(&url, &live, "alice").await;
    assert_eq!(status, 200, "{artifacts}");
    assert!(artifacts.to_string().contains("plan.md"), "{artifacts}");
    let support: Value = reqwest::Client::new()
        .get(format!("{url}/sessions/support"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(support["alive"], false, "{support}");

    // The start that follows changes nothing.
    let stored = || std::fs::read_to_string(held.join("session.json")).unwrap();
    let before = stored();
    second.task.abort();
    let _ = second.task.await;
    let (third, _) = serve_on(root.path(), port, envs.path()).await;
    let url = format!("http://{}", third.addr);
    assert_eq!(stored(), before);
    for left in [&in_a_run, &shell, "a-person"] {
        assert!(tmux_has(&socket, left), "{left} lives on");
    }

    // Relaunched, it is a Run: the same key, its configuration and its zoom.
    let (status, back) = post_as(&url, "/ext/test/sessions/old/relaunch", "bob", None).await;
    assert_eq!(status, 200, "{back}");
    let back = session_when(&url, "old", |s| s["state"] == "running").await;
    assert!(back["run_id"].is_string(), "{back}");
    assert_ne!(back["id"], WAITS);
    assert_eq!(back["config"]["model"], "m1");
    assert_eq!(back["terminal_zoom"], 150);
    assert_eq!(back["started_by"]["id"], "bob");
    assert!(!held.exists(), "its record is the Run's");
    // A page that kept its id finds it by its key.
    let (status, _) = get_as(&url, &format!("/sessions/{WAITS}/hosted"), "alice").await;
    assert_eq!(status, 404);
    let by_key = "/sessions/hosted?extension=test&key=old";
    let (status, found) = get_as(&url, by_key, "alice").await;
    assert_eq!((status, &found["id"]), (200, &back["id"]), "{found}");
    let (_, all) = call_as(
        &url,
        reqwest::Method::GET,
        "/ext/test/sessions",
        "alice",
        None,
    )
    .await;
    assert_eq!(all.to_string().matches("\"key\":\"old\"").count(), 1);
    third.task.abort();
}
