//! The Garde de pilotage of a Session hébergée, on a real daemon with the
//! test extension and a real tmux: the Operation the extension names when it
//! opens a session is asked before every gesture that drives its terminal. A
//! person it refuses gets no terminal, not even read-only, pops out no
//! window, types, configures, relaunches and terminates nothing; whom it
//! allows drives as before; a session without one is unchanged; it survives a
//! restart.

use std::path::Path;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use pdo::extension_api::{Operation, ResourceKind, Verb};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::Message;
use tokio_tungstenite::tungstenite::Error as WsError;

use crate::hosted_sessions::{
    call_as, daemon, first_role, in_path, open_as, post_as, serve_on, tmux,
};
use crate::test_extension::{self, Refusal, ACTOR_HEADER};

/// The guard the test extension names: `test/note` × `pilot`, in `p1`.
fn guard() -> Operation {
    Operation::new(
        ResourceKind::Extension {
            extension: "test".into(),
            kind: "note".into(),
        },
        Verb::Action("pilot".into()),
    )
    .in_projects(["p1"])
}

/// An agent `key` in `dir`, in `p1`, under [`guard`].
fn guarded(key: &str, dir: &Path) -> Value {
    let mut body = in_path(key, "agent", dir);
    body["project"] = json!("p1");
    body["pilot_guard"] = serde_json::to_value(guard()).unwrap();
    body
}

/// The PTY socket of `id` on `addr`, as `actor`, or the status and body of
/// its refused upgrade.
async fn pty_as(
    addr: &str,
    id: &str,
    actor: &str,
) -> Result<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    (u16, Value),
> {
    let mut request = format!("ws://{addr}/sessions/{id}/pty")
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert(ACTOR_HEADER, actor.parse().unwrap());
    tokio_tungstenite::connect_async(request)
        .await
        .map(|(ws, _)| ws)
        .map_err(refused_upgrade)
}

/// The status and body of a refused PTY upgrade.
fn refused_upgrade(error: WsError) -> (u16, Value) {
    let WsError::Http(response) = error else {
        panic!("not an HTTP refusal: {error}");
    };
    let body = response
        .body()
        .as_deref()
        .and_then(|b| serde_json::from_slice(b).ok())
        .unwrap_or(Value::Null);
    (response.status().as_u16(), body)
}

#[tokio::test]
async fn whom_the_guard_refuses_gets_nothing_of_the_terminal_and_whom_it_allows_drives_it() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, control) = daemon(envs.path()).await;
    let url = daemon.url();
    let addr = daemon.addr.to_string();
    let home = tempfile::tempdir().unwrap();
    control.set(
        Refusal::parse("test/note:pilot~bob,session:attach~carol,test/note:pilot~dave?").unwrap(),
    );

    let (status, session) = open_as(&url, "alice", guarded("g1", home.path())).await;
    assert_eq!(status, 201, "{session}");
    assert_eq!(
        session["pilot_guard"],
        serde_json::to_value(guard()).unwrap()
    );
    let id = session["id"].as_str().unwrap().to_string();

    // Bob may read the session, but not drive it: no terminal, not even read-only.
    let (status, refused) = pty_as(&addr, &id, "bob").await.unwrap_err();
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["sentence"], test_extension::sentence(&guard()));
    // The browser cannot read a refused upgrade: the access route says it in HTTP.
    let (status, refused) = access_as(&url, &id, "bob").await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["sentence"], test_extension::sentence(&guard()));
    let (status, _) = call_as(
        &url,
        reqwest::Method::GET,
        &format!("/sessions/{id}/hosted"),
        "bob",
        None,
    )
    .await;
    assert_eq!(status, 200, "the session's record stays readable");
    let (status, _) = post_as(&url, &format!("/sessions/{id}/attach"), "bob", None).await;
    assert_eq!(status, 403, "no window pops out");
    let (status, typed) = post_as(
        &url,
        "/ext/test/sessions/g1/type",
        "bob",
        Some(json!({ "text": "x" })),
    )
    .await;
    assert_eq!(status, 403, "{typed}");
    assert_eq!(typed["sentence"], test_extension::sentence(&guard()));
    let (status, _) = call_as(
        &url,
        reqwest::Method::PUT,
        &format!("/sessions/{id}/config"),
        "bob",
        Some(json!({ "model": "opus" })),
    )
    .await;
    assert_eq!(status, 403, "configure is guarded");
    let (status, _) = post_as(&url, &format!("/sessions/{id}/relaunch"), "bob", None).await;
    assert_eq!(status, 403, "relaunch is guarded");
    let (status, refused) = post_as(&url, &format!("/sessions/{id}/terminate"), "bob", None).await;
    assert_eq!(status, 403, "terminate is guarded: {refused}");
    assert_eq!(refused["sentence"], test_extension::sentence(&guard()));
    let (status, refused) = call_as(
        &url,
        reqwest::Method::DELETE,
        "/ext/test/sessions/g1",
        "bob",
        None,
    )
    .await;
    assert_eq!(status, 403, "through the Host too: {refused}");
    assert_eq!(refused["sentence"], test_extension::sentence(&guard()));

    // Dave's refusal is concealed: the session reads as one nobody has.
    let (status, hidden) = pty_as(&addr, &id, "dave").await.unwrap_err();
    assert_eq!(status, 404, "{hidden}");
    assert!(hidden.get("sentence").is_none(), "{hidden}");
    let (status, hidden) = access_as(&url, &id, "dave").await;
    assert_eq!(status, 404, "{hidden}");
    assert_eq!(hidden, no_terminal(&id), "worded as for no session");
    // So do the other gestures its guard asks, by the session's id.
    let (status, hidden) = post_as(&url, &format!("/sessions/{id}/attach"), "dave", None).await;
    assert_eq!(status, 404, "{hidden}");
    assert_eq!(hidden, no_terminal(&id), "worded as for no session");
    let (status, hidden) = call_as(
        &url,
        reqwest::Method::PUT,
        &format!("/sessions/{id}/config"),
        "dave",
        Some(json!({ "model": "opus" })),
    )
    .await;
    assert_eq!(status, 404, "{hidden}");
    assert!(hidden.get("sentence").is_none(), "{hidden}");
    let (status, hidden) = post_as(&url, &format!("/sessions/{id}/relaunch"), "dave", None).await;
    assert_eq!(status, 404, "{hidden}");
    assert!(hidden.get("sentence").is_none(), "{hidden}");
    let (status, hidden) = post_as(&url, &format!("/sessions/{id}/terminate"), "dave", None).await;
    assert_eq!(status, 404, "{hidden}");
    assert!(hidden.get("sentence").is_none(), "{hidden}");

    // Alice holds the guard and the attach: she drives it.
    assert_eq!(
        access_as(&url, &id, "alice").await,
        (200, json!({ "access": "drives" }))
    );
    let mut ws = pty_as(&addr, &id, "alice").await.expect("alice drives");
    let role = first_role(&mut ws).await;
    assert!(role["read_only"].is_null(), "{role}");
    typed_and_seen(&mut ws).await;

    // Carol holds the guard but not the attach: read-only, as before.
    let (status, watches) = access_as(&url, &id, "carol").await;
    assert_eq!(status, 200, "{watches}");
    assert_eq!(watches["access"], "read_only");
    assert!(watches["sentence"].is_string(), "{watches}");
    let mut carol = pty_as(&addr, &id, "carol").await.expect("carol watches");
    let role = first_role(&mut carol).await;
    assert!(role["read_only"].is_string(), "{role}");

    // Neither bob nor dave ended it: alice, who holds the guard, does.
    let (status, ended) = post_as(&url, &format!("/sessions/{id}/terminate"), "alice", None).await;
    assert_eq!(status, 200, "{ended}");
    assert_eq!(ended["end_reason"], "terminated");

    // A session without a guard: bob drives it as before.
    let (status, free) = open_as(&url, "alice", in_path("g2", "agent", home.path())).await;
    assert_eq!(status, 201, "{free}");
    assert!(free.get("pilot_guard").is_none(), "{free}");
    let mut bobs = pty_as(&addr, free["id"].as_str().unwrap(), "bob")
        .await
        .expect("no guard, bob drives");
    assert!(first_role(&mut bobs).await["read_only"].is_null());
}

#[tokio::test]
async fn the_terminal_routes_answer_404_for_a_session_with_no_terminal() {
    let envs = tempfile::tempdir().unwrap();
    let (daemon, _control) = daemon(envs.path()).await;
    let url = daemon.url();
    for id in ["nope", "pdo-hosted-000000000000"] {
        let (status, body) = access_as(&url, id, "alice").await;
        assert_eq!(status, 404, "{id}: {body}");
        assert_eq!(body, no_terminal(id));
        let (status, body) = post_as(&url, &format!("/sessions/{id}/attach"), "alice", None).await;
        assert_eq!(status, 404, "attach: {id}: {body}");
        assert_eq!(body, no_terminal(id));
    }
}

/// What the terminal routes answer for a session with no terminal, and for
/// one a concealed refusal hides.
fn no_terminal(id: &str) -> Value {
    json!({ "error": format!("no terminal session `{id}`") })
}

/// How `actor` may open the terminal of `id`, as the HTTP access route answers it.
async fn access_as(url: &str, id: &str, actor: &str) -> (u16, Value) {
    call_as(
        url,
        reqwest::Method::GET,
        &format!("/sessions/{id}/pty/access"),
        actor,
        None,
    )
    .await
}

/// Type `echo pilot-ok` until the terminal shows it.
async fn typed_and_seen<S>(ws: &mut S)
where
    S: futures_util::Stream<Item = Result<Message, WsError>> + futures_util::Sink<Message> + Unpin,
    <S as futures_util::Sink<Message>>::Error: std::fmt::Debug,
{
    ws.send(Message::Text(
        r#"{"type":"resize","cols":100,"rows":30}"#.into(),
    ))
    .await
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut out = String::new();
    while !out.contains("pilot-ok") {
        assert!(Instant::now() < deadline, "never answered: {out:?}");
        ws.send(Message::Binary(b"echo pilot-\"\"ok\r".to_vec().into()))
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

#[tokio::test]
async fn the_guard_survives_a_restart_of_the_daemon() {
    let root = tempfile::tempdir().unwrap();
    let envs = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let (first, _) = serve_on(root.path(), 0, envs.path()).await;
    let port = first.addr.port();
    let (status, session) = open_as(
        &format!("http://{}", first.addr),
        "alice",
        guarded("kept", home.path()),
    )
    .await;
    assert_eq!(status, 201, "{session}");
    let id = session["id"].as_str().unwrap().to_string();
    first.task.abort();
    let _ = first.task.await;

    let (second, control) = serve_on(root.path(), port, envs.path()).await;
    control.set(Refusal::parse("test/note:pilot~bob").unwrap());
    let (_, kept) = call_as(
        &format!("http://{}", second.addr),
        reqwest::Method::GET,
        "/ext/test/sessions/kept",
        "alice",
        None,
    )
    .await;
    assert_eq!(kept["pilot_guard"], serde_json::to_value(guard()).unwrap());
    let addr = second.addr.to_string();
    let (status, _) = pty_as(&addr, &id, "bob").await.unwrap_err();
    assert_eq!(status, 403);
    assert!(pty_as(&addr, &id, "alice").await.is_ok());
    second.task.abort();
    tmux(
        &pdo_session::domain::names::tmux_socket_name(port),
        &["kill-server"],
    );
}
