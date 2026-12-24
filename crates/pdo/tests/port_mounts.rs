//! A mount de port, served at its own origin `<name>.<Pages domain>` by the
//! daemon: HTTP and WebSocket to a test app on a free loopback port, the
//! framing headers replaced, the 404 and the 502, the Pages domain setting.

use std::process::Command;

use axum::extract::ws::{Message as AppMessage, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use crate::common::TestDaemon;

/// The size of the download the app serves at `/big`.
pub(crate) const BIG_BYTES: usize = 4 * 1024 * 1024;

/// The byte at `i` of the download at `/big`.
pub(crate) fn big_byte(i: usize) -> u8 {
    (i % 251) as u8
}

/// A small app: a page with an absolute link and framing headers that refuse
/// any frame, the headers it receives, an echo of a body, a download of a few
/// MiB, a WebSocket echo.
pub(crate) async fn start_app() -> (u16, tokio::task::JoinHandle<()>) {
    let app = Router::new()
        .route(
            "/",
            get(|| async {
                (
                    [
                        ("x-frame-options", "DENY"),
                        (
                            "content-security-policy",
                            "default-src 'self'; frame-ancestors 'none'",
                        ),
                    ],
                    Html("<!doctype html><a href=\"/about\">About</a>"),
                )
            }),
        )
        .route("/about", get(|| async { Html("<h1>About the app</h1>") }))
        .route(
            "/headers",
            get(|headers: HeaderMap| async move {
                let seen: serde_json::Map<String, Value> = headers
                    .iter()
                    .map(|(name, value)| {
                        (
                            name.to_string(),
                            Value::from(value.to_str().unwrap_or_default()),
                        )
                    })
                    .collect();
                Json(Value::Object(seen))
            }),
        )
        .route("/echo", post(|body: axum::body::Bytes| async move { body }))
        .route(
            "/big",
            get(|| async { (0..BIG_BYTES).map(big_byte).collect::<Vec<u8>>() }),
        )
        .route(
            "/ws",
            any(|ws: WebSocketUpgrade| async move {
                ws.on_upgrade(|mut socket| async move {
                    while let Some(Ok(message)) = socket.recv().await {
                        if let AppMessage::Text(text) = message {
                            let echo = format!("echo: {}", text.as_str());
                            if socket.send(AppMessage::Text(echo.into())).await.is_err() {
                                break;
                            }
                        }
                    }
                })
            }),
        )
        .fallback(|| async { (StatusCode::NOT_FOUND, "the app's own 404").into_response() })
        .layer(axum::extract::DefaultBodyLimit::disable());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (port, task)
}

/// A loopback port nothing listens on: bound without ever listening, so that a
/// connection is refused and no other process of the machine takes the port
/// while this lives.
pub(crate) struct SilentPort {
    pub(crate) port: u16,
    _held: tokio::net::TcpSocket,
}

pub(crate) fn silent_port() -> SilentPort {
    let held = tokio::net::TcpSocket::new_v4().unwrap();
    held.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    SilentPort {
        port: held.local_addr().unwrap().port(),
        _held: held,
    }
}

pub(crate) async fn mount_port(daemon: &TestDaemon, name: &str, port: u16) -> reqwest::Response {
    reqwest::Client::new()
        .post(format!("{}/pages", daemon.url()))
        .json(&json!({ "name": name, "port": port }))
        .send()
        .await
        .unwrap()
}

/// A client that reaches `host` at the daemon, as a browser resolving
/// `*.pages.localhost` to the loopback does.
pub(crate) fn client_for(daemon: &TestDaemon, host: &str) -> reqwest::Client {
    reqwest::Client::builder()
        .resolve(host, daemon.addr)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
}

pub(crate) fn origin(daemon: &TestDaemon, host: &str) -> String {
    format!("http://{host}:{}", daemon.addr.port())
}

/// Enter the mount de port `name` at `host` as the daemon's caller does: its
/// entry link at PDO, the ticket traded at the mount's origin. The cookie to
/// send (`__pdo_mount=…`); `None` when the entry did not set one.
pub(crate) async fn try_enter(daemon: &TestDaemon, name: &str, host: &str) -> Option<String> {
    let client = client_for(daemon, host);
    let open = client
        .get(format!("{}/pages/{name}/open", daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(open.status(), 302, "{:?}", open.text().await);
    let ticket = open.headers()["location"].to_str().unwrap().to_string();
    let entered = client.get(ticket).send().await.unwrap();
    let cookie = entered.headers().get("set-cookie")?.to_str().unwrap();
    Some(cookie.split(';').next().unwrap().to_string())
}

/// [`try_enter`] at `<name>.pages.localhost`, which must set the cookie.
pub(crate) async fn enter(daemon: &TestDaemon, name: &str) -> String {
    try_enter(daemon, name, &format!("{name}.pages.localhost"))
        .await
        .expect("the entry sets the mount's cookie")
}

#[tokio::test]
async fn a_port_mount_serves_its_app_at_the_root_of_its_own_origin() {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    let (port, _app) = start_app().await;
    let response = mount_port(&daemon, "demo", port).await;
    assert_eq!(response.status(), 201);
    let mounted: Value = response.json().await.unwrap();
    let host = "demo.pages.localhost";
    let at = origin(&daemon, host);
    assert_eq!(mounted["port"], port);
    assert!(mounted.get("directory").is_none(), "{mounted}");
    assert_eq!(mounted["origin"], at);
    assert_eq!(mounted["pages_domain"], "pages.localhost");

    let cookie = enter(&daemon, "demo").await;
    let client = client_for(&daemon, host);
    let root = client
        .get(format!("{at}/"))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(root.status(), 200);
    assert!(root.headers().get("x-frame-options").is_none());
    let pdo = format!("http://localhost:{}", daemon.addr.port());
    assert_eq!(
        root.headers()["content-security-policy"],
        format!("default-src 'self'; frame-ancestors {pdo}").as_str(),
        "only PDO may frame the app"
    );
    assert!(root.text().await.unwrap().contains("href=\"/about\""));
    let about = client
        .get(format!("{at}/about"))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert!(about.text().await.unwrap().contains("About the app"));

    // PDO's own routes are the app's at the mount's origin.
    let api = client
        .get(format!("{at}/pages"))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(api.status(), 404);
    assert_eq!(api.text().await.unwrap(), "the app's own 404");

    let seen: Value = client
        .get(format!("{at}/headers"))
        .header("cookie", format!("theme=dark; {cookie}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(seen["host"], format!("127.0.0.1:{port}"));
    assert_eq!(
        seen["x-forwarded-host"],
        format!("{host}:{}", daemon.addr.port())
    );
    assert_eq!(seen["x-forwarded-proto"], "http");
    assert_eq!(seen["x-forwarded-for"], "127.0.0.1");
    assert_eq!(
        seen["cookie"], "theme=dark",
        "the mount's cookie stays PDO's"
    );

    let body = vec![b'x'; 3 * 1024 * 1024];
    let echoed = client
        .post(format!("{at}/echo"))
        .header("cookie", &cookie)
        .body(body.clone())
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(echoed.len(), body.len(), "the body crosses whole");
}

#[tokio::test]
async fn a_websocket_reaches_the_app_through_its_mount() {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    let (port, _app) = start_app().await;
    assert_eq!(mount_port(&daemon, "live", port).await.status(), 201);
    let url = format!("ws://live.pages.localhost:{}/ws", daemon.addr.port());
    let stream = tokio::net::TcpStream::connect(daemon.addr).await.unwrap();
    let refused = tokio_tungstenite::client_async(url.as_str(), stream).await;
    match refused {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status(), 401, "no cookie, no WebSocket")
        }
        other => panic!("a WebSocket without the cookie is refused: {other:?}"),
    }
    let cookie = enter(&daemon, "live").await;
    let mut request = url.into_client_request().unwrap();
    request
        .headers_mut()
        .insert("cookie", cookie.parse().unwrap());
    let stream = tokio::net::TcpStream::connect(daemon.addr).await.unwrap();
    let (mut socket, _) = tokio_tungstenite::client_async(request, stream)
        .await
        .expect("the upgrade crosses the proxy");
    socket.send(Message::Text("hello".into())).await.unwrap();
    let answer = tokio::time::timeout(std::time::Duration::from_secs(5), socket.next())
        .await
        .expect("an answer")
        .unwrap()
        .unwrap();
    assert_eq!(answer.into_text().unwrap().as_str(), "echo: hello");
}

#[tokio::test]
async fn nothing_listening_is_a_502_and_an_unknown_or_unmounted_name_a_404() {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    let silent = silent_port();
    let port = silent.port;
    assert_eq!(mount_port(&daemon, "down", port).await.status(), 201);
    let host = "down.pages.localhost";
    let client = client_for(&daemon, host);
    let at = origin(&daemon, host);
    let cookie = enter(&daemon, "down").await;
    let down = client
        .get(format!("{at}/"))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(down.status(), 502);
    // PDO's own page stands for the app: framed by PDO only, as the app is.
    let ours = format!(
        "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors http://localhost:{}",
        daemon.addr.port()
    );
    assert_eq!(down.headers()["content-security-policy"], ours.as_str());
    let page = down.text().await.unwrap();
    assert!(
        page.contains(&format!("Nothing listens on port <code>{port}</code>")),
        "{page}"
    );

    let unmounted = reqwest::Client::new()
        .delete(format!("{}/pages/down", daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(unmounted.status(), 200);
    let gone = client
        .get(format!("{at}/"))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(gone.status(), 404);
    assert_eq!(gone.headers()["content-security-policy"], ours.as_str());
    assert!(gone
        .text()
        .await
        .unwrap()
        .contains("No port mount is named"));

    let audit: Value = reqwest::get(format!("{}/audit?target_kind=page_mount", daemon.url()))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let actions: Vec<&str> = audit
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, ["page_mount.unmounted", "page_mount.mounted"]);
    assert_eq!(audit[1]["after"]["port"], port);

    let other = "nobody.pages.localhost";
    let unknown = client_for(&daemon, other)
        .get(format!("{}/", origin(&daemon, other)))
        .send()
        .await
        .unwrap();
    assert_eq!(unknown.status(), 404);
}

#[tokio::test]
async fn a_port_mount_is_refused_a_name_no_dns_label_and_a_directory_beside_its_port() {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    let refused = mount_port(&daemon, "my_app", 5150).await;
    assert_eq!(refused.status(), 400);
    let why: Value = refused.json().await.unwrap();
    assert!(
        why["error"].as_str().unwrap().contains("DNS label"),
        "{why}"
    );
    let both = reqwest::Client::new()
        .post(format!("{}/pages", daemon.url()))
        .json(&json!({ "name": "app", "port": 5150, "directory": "/tmp" }))
        .send()
        .await
        .unwrap();
    assert_eq!(both.status(), 400);
    assert_eq!(mount_port(&daemon, "app", 5150).await.status(), 201);
    assert_eq!(mount_port(&daemon, "app", 5151).await.status(), 409);
}

#[tokio::test]
async fn the_pages_domain_is_disclosed_derived_from_the_public_url_and_settable() {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    let settings: Value = reqwest::get(format!("{}/settings", daemon.url()))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let domain = &settings["pages_domain"];
    assert_eq!(domain["effective"], "pages.localhost");
    assert_eq!(domain["default"], "pages.localhost");
    assert_eq!(domain["source"], "default");

    let put = |body: Value| {
        let url = format!("{}/settings", daemon.url());
        async move {
            reqwest::Client::new()
                .put(url)
                .json(&body)
                .send()
                .await
                .unwrap()
        }
    };
    assert_eq!(
        put(json!({ "pages_domain": "https://x.test" }))
            .await
            .status(),
        400
    );
    let stored: Value = put(json!({ "pages_domain": "Apps.Example.Test" }))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(stored["pages_domain"]["effective"], "apps.example.test");
    assert_eq!(stored["pages_domain"]["source"], "stored");

    let (port, _app) = start_app().await;
    let mounted: Value = mount_port(&daemon, "demo", port)
        .await
        .json()
        .await
        .unwrap();
    let host = "demo.apps.example.test";
    assert_eq!(mounted["origin"], origin(&daemon, host));
    // The routing reads the domain again within seconds.
    let client = client_for(&daemon, host);
    let mut answered = String::new();
    for _ in 0..50 {
        let Some(cookie) = try_enter(&daemon, "demo", host).await else {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            continue;
        };
        answered = client
            .get(format!("{}/about", origin(&daemon, host)))
            .header("cookie", cookie)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        if answered.contains("About the app") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(answered.contains("About the app"), "{answered}");
    // The former domain is PDO's again: its host names no mount.
    let former = "demo.pages.localhost";
    let pdo = client_for(&daemon, former)
        .get(format!("{}/settings", origin(&daemon, former)))
        .send()
        .await
        .unwrap();
    assert_eq!(pdo.status(), 200);
}

#[tokio::test]
async fn the_cli_mounts_a_port_and_prints_its_origin_and_the_wildcard_it_needs() {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    let (port, _app) = start_app().await;
    let daemon_url = daemon.url();
    let output = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_pdo"))
            .args(["page", "mount", "cli-app", "--port", &port.to_string()])
            .env("PDO_DAEMON_URL", daemon_url)
            .env_remove("PDO_RUN_ID")
            .env_remove("PDO_NODE_ID")
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let at = origin(&daemon, "cli-app.pages.localhost");
    assert!(
        stdout.contains(&format!("Mounted cli-app at {at}/ (port {port}).")),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "In PDO: http://localhost:{0}/#/pages/cli-app\nApp alone: http://localhost:{0}/pages/cli-app/open",
            daemon.addr.port()
        )),
        "{stdout}"
    );
    assert!(
        stdout.contains("*.pages.localhost needs a wildcard DNS record"),
        "{stdout}"
    );
}

#[tokio::test]
async fn pdo_s_own_port_is_never_served_as_an_app() {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    let own = daemon.addr.port();
    assert_eq!(mount_port(&daemon, "loop", own).await.status(), 201);
    let host = "loop.pages.localhost";
    let cookie = enter(&daemon, "loop").await;
    let refused = client_for(&daemon, host)
        .get(format!("{}/settings", origin(&daemon, host)))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), 502);
    assert!(refused
        .text()
        .await
        .unwrap()
        .contains("the daemon&#39;s own"));
}

#[tokio::test]
async fn the_list_gives_a_port_mount_its_origin_and_its_app_says_whether_it_answers() {
    let daemon = TestDaemon::spawn(|_| Ok(())).await.unwrap();
    let (port, _app) = start_app().await;
    assert_eq!(mount_port(&daemon, "shop", port).await.status(), 201);
    let down = silent_port();
    assert_eq!(mount_port(&daemon, "down", down.port).await.status(), 201);

    let listed: Value = reqwest::get(format!("{}/pages", daemon.url()))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let shop = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|mount| mount["name"] == "shop")
        .unwrap();
    assert_eq!(shop["origin"], origin(&daemon, "shop.pages.localhost"));
    assert_eq!(
        shop["runner"],
        Value::Null,
        "a mount outside any Run is on the daemon's machine"
    );

    let answers = |name: &'static str| {
        let url = format!("{}/pages/{name}/answers", daemon.url());
        async move { reqwest::get(url).await.unwrap() }
    };
    let up = answers("shop").await;
    assert_eq!(up.status(), 200);
    assert_eq!(
        up.json::<Value>().await.unwrap(),
        json!({ "answers": true })
    );
    let silent: Value = answers("down").await.json().await.unwrap();
    assert_eq!(silent["answers"], false);
    assert!(
        silent["reason"].as_str().unwrap().contains("refused"),
        "{silent}"
    );

    let unmounted = reqwest::Client::new()
        .delete(format!("{}/pages/shop", daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(unmounted.status(), 200);
    assert_eq!(answers("shop").await.status(), 404);
}
