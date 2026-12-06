//! A small installed extension the supervisor's tests start (CORE-452): built
//! through the kit like any extension, configured by its environment, so one
//! executable plays every case a test needs.
//!
//! - `FAKE_ID` (`fake`), `FAKE_NAME` (`Fake`), `FAKE_VERSION` (`0.1.0`): what
//!   the manifest declares; `FAKE_API`: the extension API version it requires;
//! - `FAKE_EXIT_MS`: exit that long after `start`, as a crash;
//! - `FAKE_CONTRACT`: the Version de contrat its handshake states (`2.0`; `none`
//!   for a build from before the number existed);
//! - `FAKE_HOOKS` (`a,b`): the hooks it declares at the handshake (`authorize`,
//!   `on_event`, `identify`, `on_create`); unset, it declares nothing and is
//!   sent every hook. Each hook it receives is recorded: `GET /calls`;
//! - `FAKE_EXIT_AT_START`: exit as soon as it is told to start (a version that
//!   cannot run); `GET /data-dir`: the data folder it was started on;
//! - `FAKE_HANG_MS`: how long `authorize` sleeps before answering (a hang);
//! - `FAKE_REFUSE` (`<resource>`): `authorize` refuses an Operation on that
//!   resource (`project`), with the reason `fake refuses <resource>`;
//! - its routes: `/whoami` (the Actor it was handed), `/uri` (the URI as the
//!   daemon received it, and the one it sees), `/headers` (the request's
//!   headers, as JSON), `/echo` (the request body, streamed back), `/stream`
//!   (three chunks, 200 ms apart), `/ws` (a WebSocket that echoes text).
#![allow(dead_code)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo_extension_kit::axum::body::Body;
use pdo_extension_kit::axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use pdo_extension_kit::axum::extract::{OriginalUri, Request};
use pdo_extension_kit::axum::http::HeaderMap;
use pdo_extension_kit::axum::response::{IntoResponse, Response};
use pdo_extension_kit::axum::routing::{any, get};
use pdo_extension_kit::axum::{Extension as Ext, Json, Router};
use pdo_extension_kit::channel::{Hook, HookSet};
use pdo_extension_kit::serde_json::{json, Value};
use pdo_extension_kit::{
    Actor, Attributes, Authorization, EntityRef, Extension, ExtensionContext, Manifest, Operation,
    UiContributions,
};

struct Fake {
    id: String,
    name: String,
    version: String,
    api: Option<String>,
    calls: Arc<Mutex<Vec<String>>>,
    data_dir: Arc<Mutex<Option<String>>>,
}

impl Fake {
    fn called(&self, what: impl Into<String>) {
        self.calls.lock().unwrap().push(what.into());
    }
}

fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

impl Extension for Fake {
    fn manifest(&self) -> Manifest {
        let manifest = Manifest::new(&self.id, &self.name, &self.version);
        match &self.api {
            Some(api) => manifest.requiring_api(api),
            None => manifest,
        }
    }

    fn hooks(&self) -> Option<HookSet> {
        let declared = std::env::var("FAKE_HOOKS").ok()?;
        Some(HookSet::of(declared.split(',').filter_map(|name| {
            Hook::ALL
                .into_iter()
                .find(|hook| hook.name() == name.trim())
        })))
    }

    fn authorize(&self, _actor: &Actor, operation: &Operation) -> Authorization {
        self.called(format!("authorize {}", operation.resource));
        if let Some(ms) = std::env::var("FAKE_HANG_MS")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            std::thread::sleep(Duration::from_millis(ms));
        }
        match std::env::var("FAKE_REFUSE") {
            Ok(resource) if operation.resource.to_string() == resource => {
                Authorization::deny(format!("fake refuses {resource}"))
            }
            _ => Authorization::Allow,
        }
    }

    fn identify(&self, _request: &pdo_extension_kit::RequestParts) -> Option<Actor> {
        self.called("identify");
        None
    }

    fn on_create(&self, _actor: &Actor, entity: &EntityRef) -> Attributes {
        self.called(format!("on_create {}", entity.kind));
        Attributes::new()
    }

    fn on_event(&self, event: &Value) {
        self.called(format!(
            "on_event {}",
            event["type"].as_str().unwrap_or("?")
        ));
    }

    fn start(&self, context: &ExtensionContext) {
        if std::env::var("FAKE_EXIT_AT_START").is_ok() {
            std::process::exit(9);
        }
        *self.data_dir.lock().unwrap() = Some(context.data_dir.display().to_string());
        if let Ok(ms) = std::env::var("FAKE_EXIT_MS") {
            let ms: u64 = ms.parse().unwrap_or(0);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(ms));
                std::process::exit(7);
            });
        }
    }

    fn ui(&self) -> Option<UiContributions> {
        Some(UiContributions::bundle(
            format!("/ext/{}/ui.js", self.id),
            19,
        ))
    }

    fn routes(&self) -> Option<Router> {
        let calls = self.calls.clone();
        let data_dir = self.data_dir.clone();
        Some(
            Router::new()
                .route(
                    "/data-dir",
                    get(move || {
                        let dir = data_dir.lock().unwrap().clone();
                        async move { Json(dir) }
                    }),
                )
                .route(
                    "/calls",
                    get(move || {
                        let calls = calls.lock().unwrap().clone();
                        async move { Json(calls) }
                    }),
                )
                .route("/whoami", get(|Ext(actor): Ext<Actor>| async move { Json(actor) }))
                .route(
                    "/uri",
                    get(|OriginalUri(original): OriginalUri, request: Request| async move {
                        Json(json!({ "original": original.to_string(), "seen": request.uri().to_string() }))
                    }),
                )
                .route("/headers", any(|headers: HeaderMap| async move { Json(headers_json(&headers)) }))
                .route("/echo", any(|body: Body| async move { Response::new(body) }))
                .route("/stream", get(stream))
                .route("/ws", get(|upgrade: WebSocketUpgrade| async move { upgrade.on_upgrade(echo) })),
        )
    }
}

fn headers_json(headers: &HeaderMap) -> Value {
    let mut out = serde_json::Map::new();
    for (name, value) in headers {
        out.insert(name.to_string(), json!(value.to_str().unwrap_or("?")));
    }
    Value::Object(out)
}

async fn stream() -> Response {
    let chunks = futures_util::stream::unfold(0, |n| async move {
        const WORDS: [&str; 3] = ["one ", "two ", "three"];
        let word = WORDS.get(n)?;
        if n > 0 {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        Some((Ok::<_, std::io::Error>(word.to_string()), n + 1))
    });
    Body::from_stream(chunks).into_response()
}

async fn echo(mut socket: WebSocket) {
    while let Some(Ok(message)) = socket.recv().await {
        if let Message::Text(text) = message {
            if socket
                .send(Message::Text(format!("echo: {text}").into()))
                .await
                .is_err()
            {
                break;
            }
        }
    }
}

fn main() -> std::process::ExitCode {
    let contract = match std::env::var("FAKE_CONTRACT").as_deref() {
        Ok("none") => None,
        Ok(text) => Some(text.parse().expect("FAKE_CONTRACT is MAJOR.MINOR")),
        Err(_) => Some(pdo_extension_kit::CONTRACT_VERSION),
    };
    pdo_extension_kit::run_built_for(
        Fake {
            id: env("FAKE_ID", "fake"),
            name: env("FAKE_NAME", "Fake"),
            version: env("FAKE_VERSION", "0.1.0"),
            api: std::env::var("FAKE_API").ok(),
            calls: Arc::default(),
            data_dir: Arc::default(),
        },
        contract,
    )
}
