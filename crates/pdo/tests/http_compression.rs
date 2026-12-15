//! The daemon compresses its answers (CORE-516), against the real daemon.
//!
//! What is proven here:
//!   1. with `Accept-Encoding: gzip`, the SPA and `GET /runs` come gzipped,
//!      with `Vary: accept-encoding`, and gunzip to the plain answer;
//!   2. without `Accept-Encoding` (the `pdo` CLI), nothing changes;
//!   3. an extension's routes are compressed too: the layer sits above the
//!      extensions' mount;
//!   4. a concealed read of a Run still answers like an unknown Run when the
//!      caller accepts gzip;
//!   5. a WebSocket upgrade still goes through;
//!   6. a tiny body, an image and a zip archive are left alone.

use std::io::Read;

use futures_util::{SinkExt, StreamExt};
use pdo::extension_api::axum::extract::ws::{Message as WsMessage, WebSocketUpgrade};
use pdo::extension_api::axum::http::header;
use pdo::extension_api::axum::response::IntoResponse;
use pdo::extension_api::axum::routing::get;
use pdo::extension_api::axum::Router;
use pdo::extension_api::{Extension, Manifest};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use crate::common::flow::{git_init, seed_solo};
use crate::common::TestDaemon;
use crate::test_extension::{Refusal, TestExtension, ACTOR_HEADER};

fn seed(repo: &std::path::Path) -> anyhow::Result<()> {
    seed_solo(repo, &[("solo", false)])
}

/// One answer: its `Content-Encoding`, its `Vary`, its body as sent.
struct Answer {
    status: u16,
    encoding: Option<String>,
    vary: String,
    body: Vec<u8>,
}

impl Answer {
    /// The body, gunzipped when it came gzipped.
    fn plain(&self) -> Vec<u8> {
        match self.encoding.as_deref() {
            Some("gzip") => {
                let mut out = Vec::new();
                flate2::read::GzDecoder::new(&self.body[..])
                    .read_to_end(&mut out)
                    .unwrap();
                out
            }
            None => self.body.clone(),
            Some(other) => panic!("unexpected encoding {other}"),
        }
    }
}

/// `GET path`, accepting gzip when `gzip`, as `actor` when given.
async fn get_raw(daemon: &TestDaemon, path: &str, gzip: bool, actor: Option<&str>) -> Answer {
    let mut request = reqwest::Client::new().get(format!("{}{path}", daemon.url()));
    if gzip {
        request = request.header("accept-encoding", "gzip");
    }
    if let Some(actor) = actor {
        request = request.header(ACTOR_HEADER, actor);
    }
    let resp = request.send().await.unwrap();
    let headers = resp.headers();
    let text = |name: &str| headers.get(name).map(|v| v.to_str().unwrap().to_string());
    Answer {
        status: resp.status().as_u16(),
        encoding: text("content-encoding"),
        vary: text("vary").unwrap_or_default().to_ascii_lowercase(),
        body: resp.bytes().await.unwrap().to_vec(),
    }
}

/// `path` asked with and without gzip: the first comes gzipped and gunzips to
/// the second, which comes plain.
async fn assert_gzipped(daemon: &TestDaemon, path: &str) {
    let gzipped = get_raw(daemon, path, true, None).await;
    let plain = get_raw(daemon, path, false, None).await;
    assert_eq!(gzipped.status, 200, "{path}");
    assert_eq!(gzipped.encoding.as_deref(), Some("gzip"), "{path}");
    assert!(
        gzipped.vary.contains("accept-encoding"),
        "{path}: {}",
        gzipped.vary
    );
    assert!(gzipped.body.len() < plain.body.len(), "{path}: not smaller");
    assert_eq!(plain.encoding, None, "{path}");
    assert_eq!(gzipped.plain(), plain.body, "{path}");
}

/// The id of the extension below.
const EXT: &str = "zip";

/// An extension with a large text answer, a tiny one, an image, an archive
/// and an echo socket.
struct Zip;

fn large_text() -> String {
    "a line of text the daemon may compress\n".repeat(200)
}

impl Extension for Zip {
    fn manifest(&self) -> Manifest {
        Manifest::new(EXT, "Compression test", "0.0.0")
    }

    fn routes(&self) -> Option<Router> {
        Some(
            Router::new()
                .route("/large", get(|| async { large_text() }))
                .route("/tiny", get(|| async { "ok" }))
                .route(
                    "/image.png",
                    get(|| async { ([(header::CONTENT_TYPE, "image/png")], vec![0u8; 4096]) }),
                )
                .route(
                    "/archive.zip",
                    get(|| async {
                        ([(header::CONTENT_TYPE, "application/zip")], vec![0u8; 4096])
                    }),
                )
                .route(
                    "/echo",
                    get(|ws: WebSocketUpgrade| async move {
                        ws.on_upgrade(|mut socket| async move {
                            while let Some(Ok(WsMessage::Text(text))) = socket.recv().await {
                                let answer = format!("echo: {}", text.as_str());
                                if socket.send(WsMessage::Text(answer.into())).await.is_err() {
                                    break;
                                }
                            }
                        })
                        .into_response()
                    }),
                ),
        )
    }
}

async fn daemon_with_zip() -> TestDaemon {
    TestDaemon::spawn_with_extensions(seed, vec![Box::new(Zip)])
        .await
        .unwrap()
}

#[tokio::test]
async fn the_spa_and_the_lists_come_gzipped_to_who_accepts_it() {
    let daemon = daemon_with_zip().await;
    // A Run, so the list is not empty.
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .json(&json!({ "pipeline": "solo", "input": "go", "target_repo": daemon.target_repo() }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 201);

    let run = resp.json::<Value>().await.unwrap()["run_id"]
        .as_str()
        .unwrap()
        .to_string();

    assert_gzipped(&daemon, "/").await;
    // The Run moves on between two reads: the list is checked, not compared.
    let gzipped = get_raw(&daemon, "/runs", true, None).await;
    assert_eq!(gzipped.status, 200);
    assert_eq!(gzipped.encoding.as_deref(), Some("gzip"));
    assert!(gzipped.vary.contains("accept-encoding"), "{}", gzipped.vary);
    let runs: Value = serde_json::from_slice(&gzipped.plain()).unwrap();
    assert!(runs.to_string().contains(&run), "{runs}");
}

#[tokio::test]
async fn a_client_without_accept_encoding_gets_its_answer_as_before() {
    let daemon = daemon_with_zip().await;
    for path in ["/", "/runs", "/ext/zip/large"] {
        let answer = get_raw(&daemon, path, false, None).await;
        assert_eq!(answer.status, 200, "{path}");
        assert_eq!(answer.encoding, None, "{path}");
    }
    let answer = get_raw(&daemon, "/ext/zip/large", false, None).await;
    assert_eq!(answer.body, large_text().into_bytes());
}

#[tokio::test]
async fn an_extension_answer_is_compressed_too() {
    let daemon = daemon_with_zip().await;
    assert_gzipped(&daemon, "/ext/zip/large").await;
}

#[tokio::test]
async fn a_tiny_body_an_image_and_an_archive_are_left_alone() {
    let daemon = daemon_with_zip().await;
    for path in [
        "/ext/zip/tiny",
        "/ext/zip/image.png",
        "/ext/zip/archive.zip",
    ] {
        let answer = get_raw(&daemon, path, true, None).await;
        assert_eq!(answer.status, 200, "{path}");
        assert_eq!(answer.encoding, None, "{path}");
    }
}

#[tokio::test]
async fn a_websocket_upgrade_still_goes_through() {
    let daemon = daemon_with_zip().await;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut request = format!("ws://{}/ext/zip/echo", daemon.addr)
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("accept-encoding", "gzip".parse().unwrap());
    let (mut socket, response) = tokio_tungstenite::connect_async(request).await.unwrap();
    assert_eq!(response.status().as_u16(), 101);
    socket.send(Message::Text("bonjour".into())).await.unwrap();
    let answer = socket.next().await.unwrap().unwrap();
    assert_eq!(answer, Message::Text("echo: bonjour".into()));
}

#[tokio::test]
async fn a_concealed_read_answers_like_an_unknown_run_when_gzip_is_accepted() {
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_with_extensions(seed, ext.boxed())
        .await
        .unwrap();
    let other = tempfile::tempdir().unwrap();
    git_init(other.path()).unwrap();
    let repo = other.path().to_string_lossy().into_owned();
    let client = reqwest::Client::new();
    let project: Value = client
        .post(format!("{}/projects", daemon.url()))
        .json(&json!({ "name": "P2", "members": [repo] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let project = project["id"].as_str().unwrap().to_string();
    let run: Value = client
        .post(format!("{}/runs", daemon.url()))
        .json(&json!({ "pipeline": "solo", "input": "go", "target_repo": repo, "project_id": project }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let run = run["run_id"].as_str().unwrap().to_string();
    control.set(Refusal::parse(&format!("run:read@{project}~bob?")).unwrap());

    // Each read of the hidden Run answers, once gunzipped if it was, what a Run
    // nobody knows answers. These answers are a few bytes, under the threshold
    // of the compression: the guard's rewrite runs before compression by the
    // layer's place, the outermost, which the `/ext` test proves.
    for path in CONCEALED_READS {
        let hidden = get_raw(&daemon, &path.replace("{}", &run), true, Some("bob")).await;
        let never = get_raw(&daemon, &path.replace("{}", UNKNOWN_RUN), true, Some("bob")).await;
        assert_eq!(hidden.status, never.status, "{path}");
        assert_ne!(hidden.status, 403, "{path}");
        let seen = String::from_utf8(hidden.plain())
            .unwrap()
            .replace(&run, UNKNOWN_RUN);
        let never = String::from_utf8(never.plain()).unwrap();
        assert_eq!(seen, never, "{path}");
    }
}

/// A Run id no Run has.
const UNKNOWN_RUN: &str = "20990101-000000-0000000";

/// Reads of one Run the guard routes again when it conceals them.
const CONCEALED_READS: &[&str] = &[
    "/runs/{}",
    "/runs/{}/events",
    "/runs/{}/pipeline",
    "/runs/{}/review/comments",
    "/runs/{}/nodes/worker/pane",
];
