//! API 0.19 — **the Sessions hébergées** (ADR-0092), on a real daemon with the
//! test extension and a real tmux: opened and terminated through the
//! extension's Host, launched with nothing of a Run and nothing written into
//! their folder, their changes on `/ws` and in `on_event`, refused by the
//! Autorisation d'opération and by a full Cap, taken back by a restarted
//! daemon, and their terminal opened like any other; relaunched, configured,
//! typed into and forgotten, their Artefacts live listed and read, their wait
//! declared by `pdo wait-user` and lifted by an Enter, `pdo complete` refused
//! in them, terminated when their extension is gone, and their Zoom du
//! terminal set by the API and the Host.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use pdo::{serve_with_config, DaemonConfig, DaemonHandle};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::Message;

use crate::common::{lock_session_cap, TestDaemon};
use crate::test_extension::{self, Control, Refusal, TestExtension, ACTOR_HEADER};

/// A daemon with the test extension whose agent sessions write their
/// environment to `<envs>/<session name>.env`, then answer as a shell does:
/// what stands for the harness of the agent.
pub(crate) async fn daemon(envs: &Path) -> (TestDaemon, Control) {
    let tail = env_tail(envs);
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_configured(
        |_| Ok(()),
        move |root, config| {
            config.tmux_cmd_override = Some(tail);
            config.sandbox_home_override = Some(root.join("home"));
            pdo::compose(config, ext.boxed(), None).unwrap();
        },
    )
    .await
    .unwrap();
    control
        .launch
        .set_env([("FIXTURE_HELLO".to_string(), "monde".to_string())].into());
    (daemon, control)
}

fn env_tail(envs: &Path) -> String {
    format!(
        "env > '{}'/\"$(tmux display-message -p '#S')\".env; PS1='$ ' exec bash --norc --noprofile -i",
        envs.display()
    )
}

/// `method path` as `actor` (the test extension's header).
pub(crate) async fn call_as(
    url: &str,
    method: reqwest::Method,
    path: &str,
    actor: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let mut request = reqwest::Client::new()
        .request(method, format!("{url}{path}"))
        .header(ACTOR_HEADER, actor);
    if let Some(body) = body {
        request = request.json(&body);
    }
    let resp = request.send().await.unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

pub(crate) async fn open_as(url: &str, actor: &str, body: Value) -> (u16, Value) {
    call_as(
        url,
        reqwest::Method::POST,
        "/ext/test/sessions",
        actor,
        Some(body),
    )
    .await
}

pub(crate) fn in_path(key: &str, kind: &str, dir: &Path) -> Value {
    json!({ "key": key, "kind": kind, "folder": { "kind": "path", "path": dir } })
}

/// The environment the session `name` was started with, once it wrote it.
pub(crate) async fn env_of(envs: &Path, name: &str) -> String {
    let file: PathBuf = envs.join(format!("{name}.env"));
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(text) = std::fs::read_to_string(&file) {
            if text.contains("PATH=") {
                return text;
            }
        }
        assert!(
            Instant::now() < deadline,
            "{} never written",
            file.display()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

pub(crate) fn tmux(socket: &str, args: &[&str]) -> std::process::Output {
    std::process::Command::new("tmux")
        .args(["-L", socket])
        .args(args)
        .output()
        .unwrap()
}

pub(crate) fn tmux_has(socket: &str, name: &str) -> bool {
    tmux(socket, &["has-session", "-t", name]).status.success()
}

fn changes_of(events: &[Value], id: &str) -> Vec<String> {
    events
        .iter()
        .filter(|e| e["type"] == "hosted_session_changed" && e["session"]["id"] == id)
        .map(|e| {
            e["session"]["state"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect()
}

async fn extension_events(control: &Control, check: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let events = control.events();
        if check(&events) {
            return events;
        }
        assert!(Instant::now() < deadline, "never came: {events:#?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The changes of `id` on `ws`, until `count` of them came (or two seconds
/// went by without them, for `0`).
async fn read_changes(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    id: &str,
    count: usize,
) -> Vec<String> {
    let window = if count == 0 { 2 } else { 10 };
    let deadline = Instant::now() + Duration::from_secs(window);
    let mut seen = Vec::new();
    while Instant::now() < deadline && (count == 0 || changes_of(&seen, id).len() < count) {
        if let Ok(Some(Ok(msg))) = tokio::time::timeout(Duration::from_millis(200), ws.next()).await
        {
            if let Ok(Ok(value)) = msg.to_text().map(serde_json::from_str::<Value>) {
                seen.push(value);
            }
        }
    }
    changes_of(&seen, id)
}

/// FP 1 and 4: an agent opens in an empty folder and in a repository, reads
/// only the extensions' text and its prompt, carries only its session's
/// variables, writes nothing in either folder; terminating it ends it.
#[tokio::test]
async fn an_agent_opens_touching_neither_its_folder_nor_a_run_and_terminates() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    control.launch.set_preamble(Some("Ligne de fixture".into()));
    let mut ws = daemon.connect_ws_as("alice").await.unwrap();
    let empty = tempfile::tempdir().unwrap();

    let mut body = in_path("a1", "agent", empty.path());
    body["config"] = json!({ "prompt": "Bonjour" });
    let (status, session) = open_as(&daemon.url(), "alice", body).await;
    assert_eq!(status, 201, "{session}");
    assert_eq!(session["state"], "running");
    assert_eq!(session["started_by"]["id"], "alice");
    let id = session["id"].as_str().unwrap().to_string();
    let run_id = session["run_id"].as_str().unwrap();
    assert_eq!(id, format!("pdo-{run_id}-__session__-iter-1"));

    let env = env_of(envs.path(), &id).await;
    assert!(env.contains(&format!("PDO_SESSION_ID={id}")), "{env}");
    assert!(env.contains("PDO_DAEMON_URL=http://localhost:"), "{env}");
    assert!(env.contains("FIXTURE_HELLO=monde"), "{env}");
    assert!(env.contains("TEST_STARTED_BY=alice"), "{env}");
    assert!(!env.contains("PDO_RUN_ID="), "{env}");
    assert!(!env.contains("PDO_NODE_ID="), "{env}");
    assert_eq!(std::fs::read_dir(empty.path()).unwrap().count(), 0);
    let primer = tree_of(&env).join(".pdo/prompts/__session__-iter-1.md");
    assert_eq!(
        std::fs::read_to_string(&primer).unwrap_or_else(|e| panic!("{}: {e}", primer.display())),
        "Ligne de fixture\n\nBonjour",
        "no preamble of the core"
    );
    let launch = control
        .launch
        .launches()
        .into_iter()
        .find(|l| l["hook"] == "session_env" && l["launch"]["session"]["id"] == id.as_str())
        .unwrap();
    assert_eq!(launch["launch"]["session"]["kind"], "hosted");
    assert_eq!(launch["launch"]["session"]["key"], "a1");
    assert_eq!(launch["launch"]["started_by"]["id"], "alice");
    assert_eq!(
        launch["launch"]["working_dir"],
        empty.path().to_str().unwrap(),
        "the extensions see the folder it runs in (CORE-323)"
    );

    // In a repository: the tree stays clean.
    let repo = tempfile::tempdir().unwrap();
    crate::common::flow::git_init(repo.path()).unwrap();
    let (status, in_repo) =
        open_as(&daemon.url(), "alice", in_path("a2", "agent", repo.path())).await;
    assert_eq!(status, 201, "{in_repo}");
    env_of(envs.path(), in_repo["id"].as_str().unwrap()).await;
    assert_eq!(
        crate::common::flow::git(repo.path(), &["status", "--porcelain"]),
        ""
    );

    let events = extension_events(&control, |e| changes_of(e, &id).len() >= 2).await;
    assert_eq!(changes_of(&events, &id), ["starting", "running"]);
    assert_eq!(read_changes(&mut ws, &id, 2).await, ["starting", "running"]);

    let (status, ended) = call_as(
        &daemon.url(),
        reqwest::Method::DELETE,
        "/ext/test/sessions/a1",
        "alice",
        None,
    )
    .await;
    assert_eq!(status, 200, "{ended}");
    assert_eq!(ended["state"], "ended");
    assert_eq!(ended["end_reason"], "terminated");
    assert!(!tmux_has(&daemon.tmux_socket(), &id));
    let events = extension_events(&control, |e| changes_of(e, &id).len() >= 3).await;
    assert_eq!(changes_of(&events, &id), ["starting", "running", "ended"]);
    let (_, read) = call_as(
        &daemon.url(),
        reqwest::Method::GET,
        "/ext/test/sessions/a1",
        "alice",
        None,
    )
    .await;
    assert_eq!(read["end_reason"], "terminated", "the record stays");
    let operations = control.asked();
    assert!(operations.iter().any(|(_, op)| op.verb
        == pdo::extension_api::Verb::Action("terminate".into())
        && op.target.as_deref() == Some(id.as_str())));
}

/// FP 2: an agent gets the Contribution au lancement of who opened it: the
/// token it carries identifies them.
#[tokio::test]
async fn an_agent_carries_the_token_of_who_opened_it() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    let home = tempfile::tempdir().unwrap();
    let (status, session) =
        open_as(&daemon.url(), "alice", in_path("sh", "agent", home.path())).await;
    assert_eq!(status, 201, "{session}");
    let id = session["id"].as_str().unwrap();
    let out = envs.path().join("token");
    let command = format!("printenv PDO_TOKEN > '{}'", out.display());
    let deadline = Instant::now() + Duration::from_secs(15);
    let token = loop {
        tmux(
            &daemon.tmux_socket(),
            &["send-keys", "-t", id, &command, "Enter"],
        );
        tokio::time::sleep(Duration::from_millis(300)).await;
        if let Ok(text) = std::fs::read_to_string(&out) {
            if !text.trim().is_empty() {
                break text.trim().to_string();
            }
        }
        assert!(Instant::now() < deadline, "the session never answered");
    };
    assert_eq!(token, "test-session.alice");
    // That token is alice, for the core and its extensions.
    let resp = reqwest::Client::new()
        .post(format!("{}/ext/test/sessions", daemon.url()))
        .bearer_auth(&token)
        .json(&in_path("by-token", "agent", home.path()))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 201);
    let opened: Value = resp.json().await.unwrap();
    assert_eq!(opened["started_by"]["id"], "alice");
}

/// A refused Operation opens nothing; the attach of its terminal is asked in
/// the Projet of its record, and refused, the terminal opens read-only.
#[tokio::test]
async fn the_gestures_are_operations_in_the_projet_of_the_session() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let home = tempfile::tempdir().unwrap();
    control.set(Refusal::parse("session:open").unwrap());
    let (status, body) = open_as(&daemon.url(), "alice", in_path("no", "agent", home.path())).await;
    assert_eq!(status, 403, "{body}");
    let (_, listed) = call_as(
        &daemon.url(),
        reqwest::Method::GET,
        "/ext/test/sessions",
        "alice",
        None,
    )
    .await;
    assert_eq!(listed, json!([]));

    control.set(Refusal::parse("session:attach@p1,session:read~bob").unwrap());
    let mut alice_ws = daemon.connect_ws_as("alice").await.unwrap();
    let mut bob_ws = daemon.connect_ws_as("bob").await.unwrap();
    let mut body = in_path("yes", "agent", home.path());
    body["project"] = json!("p1");
    let (status, session) = open_as(&daemon.url(), "alice", body).await;
    assert_eq!(status, 201, "{session}");
    // Its changes reach the connections that may read it, and no other.
    let id = session["id"].as_str().unwrap();
    assert_eq!(
        read_changes(&mut alice_ws, id, 2).await,
        ["starting", "running"]
    );
    assert!(read_changes(&mut bob_ws, id, 0).await.is_empty());
    let read = control
        .asked()
        .into_iter()
        .find(|(_, op)| {
            op.verb == pdo::extension_api::Verb::Read && op.target.as_deref() == Some(id)
        })
        .unwrap();
    assert_eq!(read.1.projects, ["p1"]);
    let url = format!(
        "ws://{}/sessions/{}/pty",
        daemon.addr,
        session["id"].as_str().unwrap()
    );
    // Refused the attach in p1, the terminal opens read-only, and says why.
    let (mut watched, _) = tokio_tungstenite::connect_async(&url)
        .await
        .expect("read-only, not refused");
    let role = first_role(&mut watched).await;
    assert_eq!(
        role["read_only"],
        "You can't attach this session here. Ask an administrator of the test extension.",
        "{role}"
    );
    // Bob may not read it either: no terminal.
    let mut bobs = url.as_str().into_client_request().unwrap();
    bobs.headers_mut()
        .insert(ACTOR_HEADER, "bob".parse().unwrap());
    assert!(
        tokio_tungstenite::connect_async(bobs).await.is_err(),
        "no read, no terminal"
    );
    let asked = control.asked();
    let attach = asked
        .iter()
        .rev()
        .find(|(_, op)| op.verb == pdo::extension_api::Verb::Action("attach".into()))
        .unwrap();
    assert_eq!(attach.1.projects, ["p1"]);
}

/// The `session` × `action` Operation the test extension refuses.
fn session_op(action: &str) -> pdo::extension_api::Operation {
    pdo::extension_api::Operation::new(
        pdo::extension_api::ResourceKind::Session,
        pdo::extension_api::Verb::Action(action.into()),
    )
}

/// The sentence the test extension gives for refusing `action` on a session.
fn session_sentence(action: &str) -> String {
    test_extension::sentence(&session_op(action))
}

/// CORE-208: a gesture an extension asks of its Host and the authorization
/// refuses answers, through the extension's route, the core's body for a
/// refused Operation: its Phrase de refus, or the generic one; a refusal of
/// another kind keeps its `{"error"}`.
#[tokio::test]
async fn a_refused_gesture_through_the_host_reads_its_phrase_de_refus() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let url = daemon.url();
    let home = tempfile::tempdir().unwrap();

    control.set(Refusal::parse("session:open").unwrap());
    let (status, body) = open_as(&url, "alice", in_path("no", "agent", home.path())).await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["error"], "operation_refused", "{body}");
    assert_eq!(body["sentence"], session_sentence("open"), "{body}");
    assert_eq!(
        body["reason"],
        test_extension::reason(&session_op("open")),
        "{body}"
    );

    control.set(Refusal::parse("session:open!").unwrap());
    let (status, body) = open_as(&url, "alice", in_path("no", "agent", home.path())).await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["error"], "operation_refused", "{body}");
    assert_eq!(
        body["sentence"],
        pdo::extension_api::GENERIC_REFUSAL,
        "{body}"
    );

    control.set(Refusal::Nothing);
    let (status, opened) = open_as(&url, "alice", in_path("t", "agent", home.path())).await;
    assert_eq!(status, 201, "{opened}");
    let gestures: [(&str, reqwest::Method, &str, Option<Value>); 6] = [
        (
            "relaunch",
            reqwest::Method::POST,
            "/ext/test/sessions/t/relaunch",
            None,
        ),
        (
            "configure",
            reqwest::Method::PUT,
            "/ext/test/sessions/t/config",
            Some(json!({ "model": "opus" })),
        ),
        (
            "terminate",
            reqwest::Method::DELETE,
            "/ext/test/sessions/t",
            None,
        ),
        (
            "type",
            reqwest::Method::POST,
            "/ext/test/sessions/t/type",
            Some(json!({ "text": "x" })),
        ),
        (
            "zoom",
            reqwest::Method::PUT,
            "/ext/test/sessions/t/zoom",
            Some(json!({ "zoom": 80 })),
        ),
        (
            "forget",
            reqwest::Method::POST,
            "/ext/test/sessions/t/forget",
            None,
        ),
    ];
    for (action, method, path, body) in gestures {
        control.set(Refusal::parse(&format!("session:{action}")).unwrap());
        let (status, refused) = call_as(&url, method, path, "alice", body).await;
        assert_eq!(status, 403, "{action}: {refused}");
        assert_eq!(refused["error"], "operation_refused", "{action}: {refused}");
        assert_eq!(
            refused["sentence"],
            session_sentence(action),
            "{action}: {refused}"
        );
    }

    // Concealed, a gesture is an ordinary 403 (ADR-0105 §1).
    control.set(Refusal::parse("session:relaunch?").unwrap());
    let (status, refused) = post_as(&url, "/ext/test/sessions/t/relaunch", "alice", None).await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(
        refused["sentence"],
        session_sentence("relaunch"),
        "{refused}"
    );

    // Any other refusal keeps its `{"error"}`, with no sentence.
    control.set(Refusal::Nothing);
    let (status, unknown) =
        post_as(&url, "/ext/test/sessions/unknown/relaunch", "alice", None).await;
    assert_eq!(status, 404, "{unknown}");
    assert!(unknown["error"].is_string(), "{unknown}");
    assert!(unknown.get("sentence").is_none(), "{unknown}");
    let (status, empty) = post_as(
        &url,
        "/ext/test/sessions/t/type",
        "alice",
        Some(json!({ "text": "" })),
    )
    .await;
    assert_eq!(status, 400, "{empty}");
    assert!(empty.get("sentence").is_none(), "{empty}");
}

/// The first role frame a PTY socket is sent.
pub(crate) async fn first_role<S>(ws: &mut S) -> Value
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(Instant::now() < deadline, "no role frame");
        let Ok(Some(Ok(Message::Text(text)))) =
            tokio::time::timeout(Duration::from_millis(100), ws.next()).await
        else {
            continue;
        };
        let frame: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if frame["type"] == "role" {
            return frame;
        }
    }
}

/// FP 5: a session takes a place of the Cap like the agent of any Run: with
/// none left it waits, saying why, and starts once one ends.
#[tokio::test]
async fn a_session_without_a_place_waits_for_one_and_says_why() {
    let _cap = lock_session_cap("1");
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    let url = daemon.url();
    let home = tempfile::tempdir().unwrap();
    let (status, _) = open_as(&url, "alice", in_path("one", "agent", home.path())).await;
    assert_eq!(status, 201);
    let gauges = daemon.get_json("/sessions").await;
    assert_eq!(gauges["live"], 1, "{gauges}");
    let (status, waiting) = open_as(&url, "alice", in_path("two", "agent", home.path())).await;
    assert_eq!(status, 201, "{waiting}");
    assert_eq!(waiting["state"], "starting", "{waiting}");
    let reason = waiting["waiting"]["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("1 of 1"), "{waiting}");

    let (status, _) = delete_as(&url, "/ext/test/sessions/one", "alice").await;
    assert_eq!(status, 200);
    let started = session_when(&url, "two", |s| s["state"] == "running").await;
    assert!(started.get("waiting").is_none(), "{started}");

    // Relaunched, the first one waits for its turn too, and takes no place
    // until then.
    let relaunch = "/ext/test/sessions/one/relaunch";
    let (status, back) = post_as(&url, relaunch, "alice", None).await;
    assert_eq!(status, 200, "{back}");
    assert_eq!(back["state"], "starting", "{back}");
    let reason = back["waiting"]["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("1 of 1"), "{back}");
    assert_eq!(daemon.get_json("/sessions").await["live"], 1);
    let (status, _) = delete_as(&url, "/ext/test/sessions/two", "alice").await;
    assert_eq!(status, 200);
    session_when(&url, "one", |s| {
        s["state"] == "running" || s["state"] == "awaiting_user"
    })
    .await;
    assert_eq!(daemon.get_json("/sessions").await["live"], 1);

    // One that waits is terminated without ever having run.
    let (_, third) = open_as(&url, "alice", in_path("three", "agent", home.path())).await;
    assert_eq!(third["state"], "starting", "{third}");
    let (status, ended) = delete_as(&url, "/ext/test/sessions/three", "alice").await;
    assert_eq!(status, 200, "{ended}");
    assert_eq!(ended["end_reason"], "terminated", "{ended}");
}

/// A daemon of the test extension on `port` over `root`, whose `HOME` is
/// `root/home`: what a restart on the same port finds.
pub(crate) async fn serve_on(root: &Path, port: u16, envs: &Path) -> (DaemonHandle, Control) {
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let mut config = DaemonConfig {
        tmux_cmd_override: Some(env_tail(envs)),
        sandbox_home_override: Some(root.join("home")),
        ..DaemonConfig::default()
    };
    pdo::compose(&mut config, ext.boxed(), None).unwrap();
    let handle = serve_with_config(
        SocketAddr::from(([127, 0, 0, 1], port)),
        root.into(),
        config,
    )
    .await
    .unwrap();
    (handle, control)
}

/// FP 3: restarted on the same port, the daemon keeps the session with who
/// started it, and its sweep spares it while killing a stray of the prefix.
#[tokio::test]
async fn a_restarted_daemon_keeps_the_session_and_its_starter() {
    let root = tempfile::tempdir().unwrap();
    let envs = tempfile::tempdir().unwrap();
    let (first, _) = serve_on(root.path(), 0, envs.path()).await;
    let port = first.addr.port();
    let url = format!("http://{}", first.addr);
    let socket = pdo_session::domain::names::tmux_socket_name(port);
    let home = tempfile::tempdir().unwrap();
    let (status, session) = open_as(&url, "alice", in_path("kept", "agent", home.path())).await;
    assert_eq!(status, 201, "{session}");
    let id = session["id"].as_str().unwrap().to_string();
    tmux(
        &socket,
        &["new-session", "-d", "-s", "pdo-hosted-stray", "sleep 600"],
    );
    first.task.abort();
    let _ = first.task.await;

    let (second, control) = serve_on(root.path(), port, envs.path()).await;
    let url = format!("http://{}", second.addr);
    let (_, kept) = call_as(
        &url,
        reqwest::Method::GET,
        "/ext/test/sessions/kept",
        "bob",
        None,
    )
    .await;
    assert_eq!(kept["state"], "running", "{kept}");
    assert_eq!(kept["started_by"]["id"], "alice");
    assert!(tmux_has(&socket, &id), "the session still runs");
    assert!(!tmux_has(&socket, "pdo-hosted-stray"), "a stray is swept");
    second.run_orphan_sweep_tick().await;
    assert!(tmux_has(&socket, &id), "and never swept");

    // Its end is announced with who started it.
    let (status, _) = call_as(
        &url,
        reqwest::Method::DELETE,
        "/ext/test/sessions/kept",
        "bob",
        None,
    )
    .await;
    assert_eq!(status, 200);
    let events = extension_events(&control, |e| {
        e.iter()
            .any(|e| e["type"] == "session_ended" && e["session"]["id"] == id.as_str())
    })
    .await;
    let ended = events
        .iter()
        .find(|e| e["type"] == "session_ended" && e["session"]["id"] == id.as_str())
        .unwrap();
    assert_eq!(ended["actor"]["id"], "alice");
    second.task.abort();
    tmux(&socket, &["kill-server"]);
}

/// The shared terminal opens on a Session hébergée like on any session.
#[tokio::test]
async fn the_terminal_of_a_hosted_session_answers() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    let home = tempfile::tempdir().unwrap();
    let (_, session) = open_as(&daemon.url(), "alice", in_path("t", "agent", home.path())).await;
    let id = session["id"].as_str().unwrap();
    let url = format!("ws://{}/sessions/{id}/pty", daemon.addr);
    let (mut ws, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    ws.send(Message::Text(
        r#"{"type":"resize","cols":100,"rows":30}"#.into(),
    ))
    .await
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut out = String::new();
    while !out.contains("hosted-ok") {
        assert!(Instant::now() < deadline, "never answered: {out:?}");
        ws.send(Message::Binary(b"echo hosted-\"\"ok\r".to_vec().into()))
            .await
            .unwrap();
        let wait = Instant::now() + Duration::from_millis(500);
        while Instant::now() < wait {
            if let Ok(Some(Ok(Message::Binary(bytes)))) =
                tokio::time::timeout(Duration::from_millis(100), ws.next()).await
            {
                out.push_str(&String::from_utf8_lossy(&bytes));
            }
        }
    }
}

pub(crate) async fn post_as(
    url: &str,
    path: &str,
    actor: &str,
    body: Option<Value>,
) -> (u16, Value) {
    call_as(url, reqwest::Method::POST, path, actor, body).await
}

pub(crate) async fn delete_as(url: &str, path: &str, actor: &str) -> (u16, Value) {
    call_as(url, reqwest::Method::DELETE, path, actor, None).await
}

pub(crate) async fn get_as(url: &str, path: &str, actor: &str) -> (u16, Value) {
    call_as(url, reqwest::Method::GET, path, actor, None).await
}

/// The session `key`, once `check` holds of it.
pub(crate) async fn session_when(url: &str, key: &str, check: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let (_, session) = get_as(url, &format!("/ext/test/sessions/{key}"), "alice").await;
        if check(&session) {
            return session;
        }
        assert!(Instant::now() < deadline, "never came: {session:#}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The Run's own tree of the session whose environment is `env`: its files are
/// there, never in the folder it works in.
pub(crate) fn tree_of(env: &str) -> PathBuf {
    let live = PathBuf::from(var(env, "PDO_LIVE_DIR"));
    let node = Path::new(".pdo/artifacts/__session__/iter-1/live");
    assert!(live.ends_with(node), "{}", live.display());
    let up = node.components().count();
    live.ancestors().nth(up).unwrap().to_path_buf()
}

/// The value of `name` in the environment `env` holds.
pub(crate) fn var(env: &str, name: &str) -> String {
    env.lines()
        .find_map(|line| line.strip_prefix(&format!("{name}=")))
        .unwrap_or_default()
        .to_string()
}

/// FP 1 and 3: a relaunched agent is the same session, started by who
/// relaunched it, with its `PDO_LIVE_DIR` kept; its Artefacts live are listed,
/// read, published, and forgotten with it.
#[tokio::test]
async fn a_session_relaunches_keeps_its_artefacts_live_and_is_forgotten() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let url = daemon.url();
    let folder = tempfile::tempdir().unwrap();
    let (status, session) = open_as(&url, "alice", in_path("r", "agent", folder.path())).await;
    assert_eq!(status, 201, "{session}");
    let id = session["id"].as_str().unwrap().to_string();
    let env = env_of(envs.path(), &id).await;
    let live = PathBuf::from(var(&env, "PDO_LIVE_DIR"));
    assert!(
        !live.starts_with(folder.path()),
        "never in the folder it works in: {}",
        live.display()
    );
    assert!(live.is_dir());

    std::fs::write(live.join("plan.md"), "# Plan").unwrap();
    let (_, listed) = get_as(&url, "/ext/test/sessions/r/live", "alice").await;
    assert_eq!(listed[0]["path"], "plan.md", "{listed}");
    let read = reqwest::get(format!("{url}/ext/test/sessions/r/live/plan.md"))
        .await
        .unwrap();
    assert_eq!(read.status().as_u16(), 200);
    assert_eq!(read.text().await.unwrap(), "# Plan");
    let events = extension_events(&control, |events| {
        events
            .iter()
            .any(|e| e["type"] == "hosted_live_artifacts_changed" && e["id"] == id.as_str())
    })
    .await;
    let change = events
        .iter()
        .find(|e| e["type"] == "hosted_live_artifacts_changed")
        .unwrap();
    assert_eq!(change["key"], "r");
    assert_eq!(change["artifacts"][0]["path"], "plan.md");

    let (status, refused) = post_as(&url, "/ext/test/sessions/r/relaunch", "bob", None).await;
    assert_eq!(
        status, 409,
        "a running session does not relaunch: {refused}"
    );
    call_as(
        &url,
        reqwest::Method::DELETE,
        "/ext/test/sessions/r",
        "alice",
        None,
    )
    .await;
    std::fs::remove_file(envs.path().join(format!("{id}.env"))).unwrap();
    let (status, relaunched) = post_as(&url, "/ext/test/sessions/r/relaunch", "bob", None).await;
    assert_eq!(status, 200, "{relaunched}");
    assert_eq!(relaunched["id"], id.as_str(), "the same session");
    assert_eq!(relaunched["state"], "running");
    assert_eq!(relaunched["started_by"]["id"], "bob");
    let env = env_of(envs.path(), &id).await;
    assert_eq!(var(&env, "TEST_STARTED_BY"), "bob", "{env}");
    assert_eq!(var(&env, "PDO_LIVE_DIR"), live.to_string_lossy());
    assert!(live.join("plan.md").is_file(), "kept across the relaunch");
    assert!(control.asked().iter().any(|(actor, op)| op.verb
        == pdo::extension_api::Verb::Action("relaunch".into())
        && matches!(actor, pdo::extension_api::Actor::Identified { id, .. } if id == "bob")));
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);

    let (status, _) = post_as(&url, "/ext/test/sessions/r/forget", "alice", None).await;
    assert_eq!(status, 409, "a live session is not forgotten");
    call_as(
        &url,
        reqwest::Method::DELETE,
        "/ext/test/sessions/r",
        "alice",
        None,
    )
    .await;
    let (status, forgotten) = post_as(&url, "/ext/test/sessions/r/forget", "alice", None).await;
    assert_eq!(status, 200, "{forgotten}");
    assert!(!live.exists(), "its state is erased");
    let (status, _) = get_as(&url, "/ext/test/sessions/r", "alice").await;
    assert_eq!(status, 404);
    extension_events(&control, |events| {
        events
            .iter()
            .any(|e| e["type"] == "hosted_session_forgotten" && e["session"]["id"] == id.as_str())
    })
    .await;
    let (status, _) = open_as(&url, "alice", in_path("r", "agent", folder.path())).await;
    assert_eq!(status, 201, "its key is free again");
}

/// A configuration is recorded for the next relaunch, on a harness the daemon
/// knows.
#[tokio::test]
async fn a_configuration_is_recorded_for_the_next_relaunch() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let url = daemon.url();
    let home = tempfile::tempdir().unwrap();
    open_as(&url, "alice", in_path("a", "agent", home.path())).await;
    let config = json!({ "model": "opus", "effort": "high", "prompt": "Deux" });
    let (status, configured) = call_as(
        &url,
        reqwest::Method::PUT,
        "/ext/test/sessions/a/config",
        "alice",
        Some(config.clone()),
    )
    .await;
    assert_eq!(status, 200, "{configured}");
    assert_eq!(configured["config"], config);
    assert_eq!(configured["state"], "running");
    assert!(control
        .asked()
        .iter()
        .any(|(_, op)| op.verb == pdo::extension_api::Verb::Action("configure".into())));
    let (status, refused) = call_as(
        &url,
        reqwest::Method::PUT,
        "/ext/test/sessions/a/config",
        "alice",
        Some(json!({ "harness": "nope" })),
    )
    .await;
    assert_eq!(status, 400, "{refused}");
}

/// FP 2: a text laid in a session waits in its input, unsubmitted; refused,
/// nothing is laid.
#[tokio::test]
async fn a_text_waits_in_the_input_until_someone_presses_enter() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let url = daemon.url();
    let home = tempfile::tempdir().unwrap();
    let (_, session) = open_as(&url, "alice", in_path("t", "agent", home.path())).await;
    let id = session["id"].as_str().unwrap().to_string();
    let socket = daemon.tmux_socket();
    let out = home.path().join("typed");
    let command = format!("echo typed > '{}'", out.display());
    // Once the session prompts, the text lands in its input line.
    let deadline = Instant::now() + Duration::from_secs(15);
    while !String::from_utf8_lossy(&tmux(&socket, &["capture-pane", "-p", "-t", &id]).stdout)
        .contains('$')
    {
        assert!(Instant::now() < deadline, "the session never prompted");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (status, body) = post_as(
        &url,
        "/ext/test/sessions/t/type",
        "alice",
        Some(json!({ "text": command })),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !String::from_utf8_lossy(&tmux(&socket, &["capture-pane", "-p", "-t", &id]).stdout)
        .contains("echo typed")
    {
        assert!(Instant::now() < deadline, "never laid");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!out.exists(), "not submitted");
    tmux(&socket, &["send-keys", "-t", &id, "Enter"]);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !out.exists() {
        assert!(Instant::now() < deadline, "never submitted");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    control.set(Refusal::parse("session:type").unwrap());
    let (status, _) = post_as(
        &url,
        "/ext/test/sessions/t/type",
        "alice",
        Some(json!({ "text": "nope" })),
    )
    .await;
    assert_eq!(status, 403);
}

/// Run the real `pdo` binary with `args`, inside the Session hébergée `id`
/// of `daemon` started by alice, `stdin` on its standard input.
pub(crate) async fn pdo_in_session(
    daemon: &TestDaemon,
    id: &str,
    args: &[&str],
    stdin: &str,
) -> (Option<i32>, String) {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let (url, id) = (daemon.url(), id.to_string());
    let mut input = tempfile::tempfile().unwrap();
    std::io::Write::write_all(&mut input, stdin.as_bytes()).unwrap();
    std::io::Seek::rewind(&mut input).unwrap();
    let output = tokio::task::spawn_blocking(move || {
        std::process::Command::new(env!("CARGO_BIN_EXE_pdo"))
            .args(&args)
            .env_remove("PDO_RUN_ID")
            .env_remove("PDO_NODE_ID")
            .env_remove("PDO_NODE_ITER")
            .env("PDO_SESSION_ID", &id)
            .env("PDO_DAEMON_URL", &url)
            .env("PDO_TOKEN", "test-session.alice")
            .stdin(input)
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(!stderr.contains("panicked"), "{stderr}");
    (output.status.code(), stderr)
}

/// FP 4 and 5: `pdo wait-user` in a Session hébergée declares its wait, an
/// Enter typed in its terminal lifts it; `pdo complete` is refused and the
/// session goes on.
#[tokio::test]
async fn wait_user_declares_the_wait_and_complete_is_refused_in_a_hosted_session() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let url = daemon.url();
    let home = tempfile::tempdir().unwrap();
    let (_, session) = open_as(&url, "alice", in_path("w", "agent", home.path())).await;
    let id = session["id"].as_str().unwrap().to_string();

    let (code, stderr) = pdo_in_session(
        &daemon,
        &id,
        &["wait-user", "--message", "Quelle base ?"],
        "",
    )
    .await;
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stderr.contains("now awaiting the user"), "{stderr}");
    let waiting = session_when(&url, "w", |s| s["state"] == "awaiting_user").await;
    assert_eq!(waiting["wait_message"], "Quelle base ?");
    let wait = control
        .asked()
        .into_iter()
        .find(|(_, op)| op.verb == pdo::extension_api::Verb::Action("wait_user".into()))
        .unwrap();
    assert!(
        matches!(&wait.0, pdo::extension_api::Actor::Identified { id, .. } if id == "alice"),
        "the agent acts as who started it: {:?}",
        wait.0
    );
    let (code, stderr) = pdo_in_session(
        &daemon,
        &id,
        &["wait-user", "--message", "Quelle base ?"],
        "",
    )
    .await;
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stderr.contains("legal no-op"), "{stderr}");

    let (code, stderr) = pdo_in_session(&daemon, &id, &["complete"], "").await;
    assert_eq!(code, Some(3), "{stderr}");
    assert!(stderr.contains("REFUSED"), "{stderr}");
    assert!(stderr.contains("hosted session"), "{stderr}");
    for command in ["fail", "skip"] {
        let (code, stderr) = pdo_in_session(&daemon, &id, &[command, "--reason", "x"], "").await;
        assert_eq!(code, Some(3), "{command}: {stderr}");
    }
    let (_, still) = get_as(&url, "/ext/test/sessions/w", "alice").await;
    assert_eq!(still["state"], "awaiting_user", "the session goes on");
    assert!(tmux_has(&daemon.tmux_socket(), &id));

    let pty = format!("ws://{}/sessions/{id}/pty", daemon.addr);
    let (mut ws, _) = tokio_tungstenite::connect_async(&pty).await.unwrap();
    ws.send(Message::Text(
        r#"{"type":"resize","cols":100,"rows":30}"#.into(),
    ))
    .await
    .unwrap();
    ws.send(Message::Binary(b"postgres".to_vec().into()))
        .await
        .unwrap();
    ws.send(Message::Binary(b"\r".to_vec().into()))
        .await
        .unwrap();
    let resumed = session_when(&url, "w", |s| s["state"] == "running").await;
    assert!(resumed.get("wait_message").is_none(), "{resumed}");

    call_as(
        &url,
        reqwest::Method::DELETE,
        "/ext/test/sessions/w",
        "alice",
        None,
    )
    .await;
    let (code, stderr) = pdo_in_session(&daemon, &id, &["wait-user"], "").await;
    assert_eq!(code, Some(3), "an ended session waits for nobody: {stderr}");
    assert!(stderr.contains("hosted_session_not_running"), "{stderr}");

    // The route the CLI calls: a name no session holds is named.
    let unknown = reqwest::Client::new()
        .post(format!("{url}/sessions/pdo-hosted-nobody/wait-user"))
        .json(&json!({ "message": "anyone?" }))
        .send()
        .await
        .unwrap();
    assert_eq!(unknown.status().as_u16(), 404);
    let body: Value = unknown.json().await.unwrap();
    assert_eq!(body["error"], "hosted_session_not_found");
}

/// A daemon without the extension of a live Session hébergée terminates it
/// at boot and keeps its record.
#[tokio::test]
async fn a_daemon_without_its_extension_terminates_the_session_and_keeps_it() {
    let root = tempfile::tempdir().unwrap();
    let envs = tempfile::tempdir().unwrap();
    let (first, _) = serve_on(root.path(), 0, envs.path()).await;
    let port = first.addr.port();
    let url = format!("http://{}", first.addr);
    let socket = pdo_session::domain::names::tmux_socket_name(port);
    let home = tempfile::tempdir().unwrap();
    let (status, session) = open_as(&url, "alice", in_path("orphan", "agent", home.path())).await;
    assert_eq!(status, 201, "{session}");
    let id = session["id"].as_str().unwrap().to_string();
    first.task.abort();
    let _ = first.task.await;

    let mut config = DaemonConfig {
        tmux_cmd_override: Some(env_tail(envs.path())),
        sandbox_home_override: Some(root.path().join("home")),
        ..DaemonConfig::default()
    };
    pdo::compose(&mut config, Vec::new(), None).unwrap();
    let second = serve_with_config(
        SocketAddr::from(([127, 0, 0, 1], port)),
        root.path().into(),
        config,
    )
    .await
    .unwrap();
    assert!(!tmux_has(&socket, &id), "its process is killed");
    let (_, record) = get_as(
        &format!("http://{}", second.addr),
        &format!("/sessions/{id}/hosted"),
        "alice",
    )
    .await;
    assert_eq!(record["state"], "ended", "{record}");
    assert_eq!(record["end_reason"], "terminated");
    assert_eq!(record["key"], "orphan");
    second.task.abort();
    tmux(&socket, &["kill-server"]);
}

/// The messages of `ws` until `done` holds of them, or `secs` went by.
async fn read_messages(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    secs: u64,
    done: impl Fn(&[Value]) -> bool,
) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(secs);
    let mut seen = Vec::new();
    while Instant::now() < deadline && !done(&seen) {
        if let Ok(Some(Ok(msg))) = tokio::time::timeout(Duration::from_millis(200), ws.next()).await
        {
            if let Ok(Ok(value)) = msg.to_text().map(serde_json::from_str::<Value>) {
                seen.push(value);
            }
        }
    }
    seen
}

/// The zooms the changes of `id` carried, in order.
fn zooms_of(messages: &[Value], id: &str) -> Vec<u64> {
    messages
        .iter()
        .filter(|m| m["type"] == "hosted_session_changed" && m["session"]["id"] == id)
        .filter_map(|m| m["session"]["terminal_zoom"].as_u64())
        .collect()
}

/// A concealed refusal of `session` × `read` answers each read of the
/// session exactly as for a name no session has.
#[tokio::test]
async fn a_concealed_session_answers_like_an_unknown_one() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let url = daemon.url();
    let home = tempfile::tempdir().unwrap();
    let mut body = in_path("hidden", "agent", home.path());
    body["project"] = json!("p1");
    let (status, session) = open_as(&url, "alice", body).await;
    assert_eq!(status, 201, "{session}");
    let id = session["id"].as_str().unwrap().to_string();
    let unknown = "pdo-hosted-nobody-knows";
    control.set(Refusal::parse("session:read@p1~bob?").unwrap());

    for path in [
        "/sessions/{}/hosted",
        "/sessions/{}/events",
        "/sessions/{}/live",
        "/sessions/{}/terminal-zoom",
    ] {
        let (status, seen) = get_as(&url, &path.replace("{}", &id), "bob").await;
        let seen = serde_json::from_str::<Value>(&seen.to_string().replace(&id, unknown)).unwrap();
        let never = get_as(&url, &path.replace("{}", unknown), "bob").await;
        assert_eq!((status, seen), never, "{path}");
    }
    let (status, _) = get_as(&url, &format!("/sessions/{id}/hosted"), "alice").await;
    assert_eq!(status, 200);

    let by_key = |key: &str| format!("/sessions/hosted?extension=test&key={key}");
    let (status, read) = get_as(&url, &by_key("hidden"), "alice").await;
    assert_eq!((status, &read["id"]), (200, &json!(id)), "{read}");
    assert!(read.get("driving").is_some(), "{read}");
    let (_, never) = get_as(&url, &by_key("nobody"), "bob").await;
    let never = never.to_string().replace("nobody", "hidden");
    for refusal in ["session:read@p1~bob?", "session:read@p1~bob"] {
        control.set(Refusal::parse(refusal).unwrap());
        let (status, seen) = get_as(&url, &by_key("hidden"), "bob").await;
        assert_eq!(
            (status, seen.to_string()),
            (404, never.clone()),
            "a key is easy to guess"
        );
    }
    let (status, _) = get_as(&url, &format!("/sessions/{id}/hosted"), "bob").await;
    assert_eq!(status, 403, "without the mark, the refusal stays readable");
}

/// CORE-124: the Zoom du terminal of a Session hébergée is set by the API
/// (any Poste) and by the Host, an Operation `session` × `zoom` in its
/// Projet, out of range refused; its change, and every Operation on the
/// session, reach on `/ws` only the connections that may read it.
#[tokio::test]
async fn the_zoom_of_a_terminal_is_set_by_the_api_and_the_host_and_reaches_who_may_read_it() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let url = daemon.url();
    let home = tempfile::tempdir().unwrap();
    control.set(Refusal::parse("session:read~bob").unwrap());
    let mut alice_ws = daemon.connect_ws_as("alice").await.unwrap();
    let mut bob_ws = daemon.connect_ws_as("bob").await.unwrap();
    let mut body = in_path("z", "agent", home.path());
    body["project"] = json!("p1");
    let (status, session) = open_as(&url, "alice", body).await;
    assert_eq!(status, 201, "{session}");
    assert_eq!(session["terminal_zoom"], 100);
    let id = session["id"].as_str().unwrap().to_string();
    let zoom_path = format!("/sessions/{id}/terminal-zoom");

    let (status, read) = get_as(&url, &zoom_path, "alice").await;
    assert_eq!(
        (status, read),
        (200, json!({ "zoom": 100, "hosted": true }))
    );
    let (status, _) = get_as(&url, &zoom_path, "bob").await;
    assert_eq!(status, 403, "bob may not read the session");
    let (status, other) = get_as(&url, "/sessions/pdo-r1-impl-iter-1/terminal-zoom", "bob").await;
    assert_eq!(
        (status, other),
        (200, json!({ "zoom": 100, "hosted": false })),
        "any other session is at 100 %"
    );

    let put = |actor: &'static str, path: String, zoom: Value| {
        let url = url.clone();
        async move {
            call_as(
                &url,
                reqwest::Method::PUT,
                &path,
                actor,
                Some(json!({ "zoom": zoom })),
            )
            .await
        }
    };
    let (status, set) = put("alice", zoom_path.clone(), json!(150)).await;
    assert_eq!((status, set), (200, json!({ "zoom": 150, "hosted": true })));
    let zoom = control
        .asked()
        .into_iter()
        .rev()
        .find(|(_, op)| op.verb == pdo::extension_api::Verb::Action("zoom".into()))
        .unwrap();
    assert_eq!(zoom.1.target.as_deref(), Some(id.as_str()));
    assert_eq!(zoom.1.projects, ["p1"]);
    let (status, _) = put("alice", zoom_path.clone(), json!(20)).await;
    assert_eq!(status, 400, "out of range");
    let (status, _) = put(
        "alice",
        "/sessions/pdo-hosted-none/terminal-zoom".into(),
        json!(100),
    )
    .await;
    assert_eq!(status, 404, "not a hosted session");

    // By the extension's Host.
    let (status, zoomed) = put("alice", "/ext/test/sessions/z/zoom".into(), json!(75)).await;
    assert_eq!(status, 200, "{zoomed}");
    assert_eq!(zoomed["terminal_zoom"], 75);
    let (_, read) = get_as(&url, &zoom_path, "alice").await;
    assert_eq!(read["zoom"], 75);

    // Refused: nothing changes.
    control.set(Refusal::parse("session:zoom,session:read~bob").unwrap());
    let (status, refused) = put("alice", zoom_path.clone(), json!(200)).await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["error"], "operation_refused");
    let (status, refused) = put("alice", "/ext/test/sessions/z/zoom".into(), json!(80)).await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["error"], "operation_refused", "{refused}");
    assert_eq!(refused["sentence"], session_sentence("zoom"), "{refused}");
    let (_, read) = get_as(&url, &zoom_path, "alice").await;
    assert_eq!(read["zoom"], 75);

    let seen = read_messages(&mut alice_ws, 10, |seen| zooms_of(seen, &id).contains(&75)).await;
    assert_eq!(
        zooms_of(&seen, &id).last(),
        Some(&75),
        "every Poste follows"
    );
    assert!(
        seen.iter().any(|m| m["type"] == "operation_applied"
            && m["operation"]["resource"] == "session"
            && m["operation"]["verb"]["action"] == "zoom"),
        "{seen:#?}"
    );
    let bob_saw = read_messages(&mut bob_ws, 2, |_| false).await;
    let about_the_session: Vec<_> = bob_saw
        .iter()
        .filter(|m| {
            m["session"]["id"] == id.as_str()
                || (m["type"] == "operation_applied" && m["operation"]["resource"] == "session")
        })
        .collect();
    assert!(
        about_the_session.is_empty(),
        "who may not read the session hears nothing of it, its opening included: {about_the_session:#?}"
    );
}

/// CORE-125: the detail of a session reads and drives it by its id, with the
/// extension's gestures (the same Opérations, the same refusals); its
/// journal and Artefacts live are read there too; the counter
/// of the test page counts the live sessions of who asks.
#[tokio::test]
async fn the_detail_of_a_session_reads_and_drives_it_by_its_id() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let url = daemon.url();
    let folder = tempfile::tempdir().unwrap();
    let mut body = in_path("d", "agent", folder.path());
    body["project"] = json!("p1");
    let (status, session) = open_as(&url, "alice", body).await;
    assert_eq!(status, 201, "{session}");
    let id = session["id"].as_str().unwrap().to_string();
    session_when(&url, "d", |s| s["state"] == "running").await;

    let (status, read) = get_as(&url, &format!("/sessions/{id}/hosted"), "bob").await;
    assert_eq!(status, 200, "{read}");
    assert_eq!(read["key"], "d");
    assert_eq!(read["extension"], "test");
    assert_eq!(read["project"], "p1");
    assert_eq!(read["driving"], Value::Null, "no terminal shows it");
    let (_, counter) = get_as(&url, "/ext/test/counter", "alice").await;
    assert_eq!(counter["count"], 1, "{counter}");
    assert_eq!(counter["accent"], false);
    let (_, counter) = get_as(&url, "/ext/test/counter", "bob").await;
    assert_eq!(counter["count"], 0, "bob started none: {counter}");

    let (status, configured) = call_as(
        &url,
        reqwest::Method::PUT,
        &format!("/sessions/{id}/config"),
        "bob",
        Some(json!({ "model": "opus", "prompt": "Hi" })),
    )
    .await;
    assert_eq!(status, 200, "{configured}");
    assert_eq!(
        configured["config"],
        json!({ "model": "opus", "prompt": "Hi" })
    );

    let env = env_of(envs.path(), &id).await;
    let live = PathBuf::from(var(&env, "PDO_LIVE_DIR"));
    std::fs::write(live.join("plan.md"), "# Plan").unwrap();
    let (status, listed) = get_as(&url, &format!("/sessions/{id}/live"), "alice").await;
    assert_eq!(status, 200);
    assert_eq!(listed[0]["path"], "plan.md", "{listed}");
    let file = reqwest::Client::new()
        .get(format!("{url}/sessions/{id}/live/plan.md"))
        .header(ACTOR_HEADER, "alice")
        .send()
        .await
        .unwrap();
    assert_eq!(file.status().as_u16(), 200);
    assert_eq!(
        file.headers()["content-type"].to_str().unwrap(),
        "text/markdown; charset=utf-8"
    );
    assert!(file.headers().get("content-disposition").is_none());
    assert_eq!(file.text().await.unwrap(), "# Plan");
    let download = reqwest::get(format!("{url}/sessions/{id}/live/plan.md?download"))
        .await
        .unwrap();
    assert_eq!(
        download.headers()["content-disposition"].to_str().unwrap(),
        "attachment; filename=\"plan.md\""
    );
    let (status, _) = get_as(&url, &format!("/sessions/{id}/live/nope.md"), "alice").await;
    assert_eq!(status, 404);

    control.set(Refusal::parse("session:terminate").unwrap());
    let (status, refused) =
        post_as(&url, &format!("/sessions/{id}/terminate"), "alice", None).await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["error"], "operation_refused", "{refused}");
    assert!(
        refused["message"].as_str().unwrap().contains("terminate"),
        "{refused}"
    );
    control.set(Refusal::Nothing);
    let (status, ended) = post_as(&url, &format!("/sessions/{id}/terminate"), "alice", None).await;
    assert_eq!(status, 200, "{ended}");
    assert_eq!(ended["state"], "ended");
    assert_eq!(ended["end_reason"], "terminated");
    let terminate = control
        .asked()
        .into_iter()
        .rev()
        .find(|(_, op)| op.verb == pdo::extension_api::Verb::Action("terminate".into()))
        .unwrap();
    assert_eq!(terminate.1.target.as_deref(), Some(id.as_str()));
    assert_eq!(terminate.1.projects, ["p1"]);
    let (_, counter) = get_as(&url, "/ext/test/counter", "alice").await;
    assert_eq!(counter["count"], 0, "an ended session is not counted");

    let (status, relaunched) =
        post_as(&url, &format!("/sessions/{id}/relaunch"), "bob", None).await;
    assert_eq!(status, 200, "{relaunched}");
    assert_eq!(relaunched["state"], "running");
    assert_eq!(relaunched["started_by"]["id"], "bob");
    let (status, refused) = post_as(&url, &format!("/sessions/{id}/relaunch"), "bob", None).await;
    assert_eq!(
        status, 409,
        "a running session does not relaunch: {refused}"
    );

    let (status, events) = get_as(&url, &format!("/sessions/{id}/events"), "alice").await;
    assert_eq!(status, 200);
    let kinds: Vec<&str> = events
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "opened",
            "running",
            "configured",
            "terminated",
            "relaunched",
            "running"
        ]
    );
    assert_eq!(events[0]["by"]["id"], "alice");
    assert_eq!(events[4]["by"]["id"], "bob");

    // `pdo wait-user` from the session: the counter of who started it is
    // accented.
    let (code, out) =
        pdo_in_session(&daemon, &id, &["wait-user", "--message", "Which DB?"], "").await;
    assert_eq!(code, Some(0), "{out}");
    let (_, counter) = get_as(&url, "/ext/test/counter", "bob").await;
    assert_eq!(counter["count"], 1, "{counter}");
    assert_eq!(counter["accent"], true, "{counter}");
    assert!(
        counter["detail"].as_str().unwrap().contains("1 waiting"),
        "{counter}"
    );

    control.set(Refusal::parse("session:read~bob").unwrap());
    for tail in ["hosted", "events", "live", "live/plan.md"] {
        let (status, _) = get_as(&url, &format!("/sessions/{id}/{tail}"), "bob").await;
        assert_eq!(status, 403, "bob may not read the session: {tail}");
    }
    control.set(Refusal::Nothing);
    for (method, tail) in [
        (reqwest::Method::GET, "hosted"),
        (reqwest::Method::GET, "live"),
        (reqwest::Method::POST, "terminate"),
        (reqwest::Method::POST, "relaunch"),
    ] {
        let (status, _) = call_as(
            &url,
            method,
            &format!("/sessions/pdo-hosted-none/{tail}"),
            "alice",
            None,
        )
        .await;
        assert_eq!(status, 404, "{tail}");
    }
    let (status, _) = get_as(&url, "/ext/test/sessions/never/live", "alice").await;
    assert_eq!(
        status, 404,
        "a key the extension never gave is not an empty list"
    );
}

/// Where a test writes the transcript of the conversation of an agent session.
enum Transcript {
    /// Under the `CLAUDE_CONFIG_DIR` the extension gives the launches.
    UnderClaudeConfigDir,
    /// Nowhere: nobody spoke to it.
    Nowhere,
}

/// Open an agent session as `alice` with an extension giving every launch a
/// `CLAUDE_CONFIG_DIR`, write its transcript `where_`, terminate and relaunch
/// it: its conversation id before and after the relaunch (CORE-138).
async fn relaunched_conversation(where_: Transcript) -> (String, String) {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let cfg = tempfile::tempdir().unwrap();
    control.launch.set_env(
        [(
            pdo_kernel::extension_host::CLAUDE_CONFIG_DIR.to_string(),
            cfg.path().to_string_lossy().into_owned(),
        )]
        .into(),
    );
    let url = daemon.url();
    let folder = tempfile::tempdir().unwrap();
    let (status, session) = open_as(&url, "alice", in_path("c138", "agent", folder.path())).await;
    assert_eq!(status, 201, "{session}");
    let id = session["id"].as_str().unwrap().to_string();
    let env = env_of(envs.path(), &id).await;
    assert_eq!(
        var(&env, pdo_kernel::extension_host::CLAUDE_CONFIG_DIR),
        cfg.path().to_string_lossy()
    );
    let run_id = session["run_id"].as_str().unwrap();
    let before = daemon.pinned_session_id(run_id, "__session__").await;
    if let Transcript::UnderClaudeConfigDir = where_ {
        let cwd = session["cwd"].as_str().unwrap();
        let dir = cfg.path().join("projects").join(
            pdo_harness::domain::claude_transcript::encode_working_dir(Path::new(cwd)),
        );
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{before}.jsonl")), "{\"type\":\"user\"}\n").unwrap();
    }
    call_as(
        &url,
        reqwest::Method::DELETE,
        "/ext/test/sessions/c138",
        "alice",
        None,
    )
    .await;
    // The relaunch writes its own environment: the folder it runs with.
    std::fs::remove_file(envs.path().join(format!("{id}.env"))).unwrap();
    let (status, relaunched) =
        post_as(&url, "/ext/test/sessions/c138/relaunch", "alice", None).await;
    assert_eq!(status, 200, "{relaunched}");
    let env = env_of(envs.path(), &id).await;
    assert_eq!(
        var(&env, pdo_kernel::extension_host::CLAUDE_CONFIG_DIR),
        cfg.path().to_string_lossy()
    );
    let after = daemon.pinned_session_id(run_id, "__session__").await;
    (before, after)
}

#[tokio::test]
async fn a_relaunch_resumes_a_conversation_written_under_the_claude_config_dir() {
    let (before, after) = relaunched_conversation(Transcript::UnderClaudeConfigDir).await;
    assert_eq!(before, after, "resumed");
}

#[tokio::test]
async fn a_relaunch_starts_a_new_conversation_when_none_was_written() {
    let (before, after) = relaunched_conversation(Transcript::Nowhere).await;
    assert_ne!(before, after, "a new conversation");
}
