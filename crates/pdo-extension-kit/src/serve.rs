//! The serving side of the channel: what [`run`] does.

use std::io::Read;
use std::os::fd::FromRawFd;
use std::os::unix::net::UnixListener as StdUnixListener;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use axum::extract::{OriginalUri, Request, State};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use pdo_extension_api::channel::{
    Handshake, StartRequest, ACTOR_HEADER, CHANNEL_VERSION, CONTROL_PREFIX, ENV_SECRET,
    HANDSHAKE_PATH, LISTEN_FD, NO_ROUTE_HEADER, ORIGINAL_URI_HEADER, SECRET_HEADER, START_PATH,
};
use pdo_extension_api::{Actor, Extension, ExtensionContext};

use crate::hooks;

/// Serve `extension` over the channel the daemon handed to this process, until
/// the daemon is gone. The one line of an extension's `main`.
///
/// Exits with a failure, saying why on the standard error, when the process
/// was not started by a daemon (no secret, no channel).
pub fn run(extension: impl Extension) -> ExitCode {
    match serve(Arc::new(extension)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("pdo extension: {why}");
            ExitCode::FAILURE
        }
    }
}

/// What the daemon handed this process.
struct Channel {
    secret: String,
}

fn channel_from_env() -> Result<Channel, String> {
    let secret = std::env::var(ENV_SECRET).map_err(|_| {
        format!(
            "{ENV_SECRET} is not set: this executable is an extension, started by a PDO daemon \
             that hands it its channel"
        )
    })?;
    Ok(Channel { secret })
}

fn serve(extension: Arc<dyn Extension>) -> Result<(), String> {
    let channel = channel_from_env()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("cannot start the async runtime: {e}"))?;
    // SAFETY: the daemon starts this process with its listening socket on
    // `LISTEN_FD` (`channel.rs`), and nothing else of this process owns it.
    let listener = unsafe { StdUnixListener::from_raw_fd(LISTEN_FD) };
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("the channel (descriptor {LISTEN_FD}) is not a socket: {e}"))?;
    if extension.hooks().is_none() {
        eprintln!(
            "pdo extension: this extension does not declare its hooks, so the daemon sends it every \
             one of them. Put #[pdo_extension_kit::extension] on its `impl Extension` block to \
             declare the hooks it overrides."
        );
    }
    exit_with_the_daemon();
    runtime.block_on(async move {
        let listener = tokio::net::UnixListener::from_std(listener)
            .map_err(|e| format!("cannot listen on the channel: {e}"))?;
        let app = app(extension, channel);
        axum::serve(listener, app)
            .await
            .map_err(|e| format!("the channel stopped: {e}"))
    })
}

/// The daemon holds the write end of this process's standard input: when it
/// closes (the daemon stopped or died), so does this process.
fn exit_with_the_daemon() {
    std::thread::spawn(|| {
        let mut stdin = std::io::stdin();
        let mut buf = [0u8; 64];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) | Err(_) => std::process::exit(0),
                Ok(_) => {}
            }
        }
    });
}

/// The router the daemon talks to: the channel's own paths, then the
/// extension's routes, all behind the secret.
fn app(extension: Arc<dyn Extension>, channel: Channel) -> Router {
    let routes = extension.routes();
    let declared = extension.hooks();
    let handshake = handshake(extension.as_ref(), routes.is_some());
    let hook_routes = hooks::router(&extension, &declared);
    let started = Arc::new(AtomicBool::new(false));
    let control = Router::new()
        .route(
            HANDSHAKE_PATH,
            get(move || {
                let handshake = handshake.clone();
                async move { Json(handshake) }
            }),
        )
        .route(
            START_PATH,
            post(move |Json(request): Json<StartRequest>| {
                let (extension, started) = (extension.clone(), started.clone());
                async move {
                    // Once: a second ask changes nothing.
                    if !started.swap(true, Ordering::SeqCst) {
                        extension.start(&ExtensionContext::new(request.data_dir));
                    }
                    StatusCode::NO_CONTENT
                }
            }),
        );
    routes
        .unwrap_or_default()
        .fallback(no_route)
        .merge(control)
        .merge(hook_routes)
        .layer(middleware::from_fn_with_state(
            Arc::new(channel.secret),
            guard,
        ))
}

fn handshake(extension: &dyn Extension, routes: bool) -> Handshake {
    Handshake {
        channel: CHANNEL_VERSION,
        manifest: extension.manifest(),
        // In the catalogue's terms: the 0.1 slots mapped onto their locations.
        ui: extension.ui().map(|mut ui| {
            ui.contributions = ui.catalogue();
            ui.slots.clear();
            ui
        }),
        cli: extension.cli(),
        routes,
        hooks: extension.hooks().map(|set| set.to_vec()),
    }
}

/// Refuse a request that does not carry the secret; give an extension's
/// route the Actor and the URI the daemon resolved, without the secret.
async fn guard(State(secret): State<Arc<String>>, mut request: Request, next: Next) -> Response {
    let presented = request
        .headers_mut()
        .remove(SECRET_HEADER)
        .and_then(|v| v.to_str().ok().map(str::to_owned));
    if !presented.is_some_and(|presented| same(&presented, &secret)) {
        return (StatusCode::UNAUTHORIZED, "the channel's secret is missing").into_response();
    }
    if !request.uri().path().starts_with(CONTROL_PREFIX) {
        let actor = request
            .headers()
            .get(ACTOR_HEADER)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| serde_json::from_str::<Actor>(v).ok());
        if let Some(actor) = actor {
            request.extensions_mut().insert(actor);
        }
        let original = request
            .headers()
            .get(ORIGINAL_URI_HEADER)
            .and_then(|v: &HeaderValue| v.to_str().ok())
            .and_then(|v| v.parse().ok());
        if let Some(uri) = original {
            request.extensions_mut().insert(OriginalUri(uri));
        }
    }
    next.run(request).await
}

/// Constant-time comparison, so the secret is not guessed byte by byte.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}

/// What no route of the extension matched: the daemon answers it as it does
/// for a compiled extension.
async fn no_route() -> Response {
    (StatusCode::NOT_FOUND, [(NO_ROUTE_HEADER, "1")]).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::routing::get;
    use pdo_extension_api::Manifest;
    use tower_service::Service;

    struct Hello;
    impl Extension for Hello {
        fn manifest(&self) -> Manifest {
            Manifest::new("hello", "Hello", "0.1.0")
        }
        fn routes(&self) -> Option<Router> {
            Some(Router::new().route(
                "/who",
                get(
                    |axum::Extension(actor): axum::Extension<Actor>,
                     OriginalUri(uri): OriginalUri| async move {
                        format!("{} {}", actor.kind(), uri.path())
                    },
                ),
            ))
        }
    }

    fn channel() -> Channel {
        Channel {
            secret: "s3cret".into(),
        }
    }

    async fn call(app: &mut Router, request: axum::http::Request<Body>) -> (StatusCode, String) {
        let response = app.call(request).await.unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    fn get_with(path: &str, secret: Option<&str>) -> axum::http::Request<Body> {
        let mut request = axum::http::Request::builder().uri(path);
        if let Some(secret) = secret {
            request = request.header(SECRET_HEADER, secret);
        }
        request.body(Body::empty()).unwrap()
    }

    #[tokio::test]
    async fn a_request_without_the_secret_is_refused() {
        let mut app = app(Arc::new(Hello), channel());
        let (status, _) = call(&mut app, get_with(HANDSHAKE_PATH, None)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _) = call(&mut app, get_with("/who", Some("wrong"))).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn the_handshake_tells_who_the_extension_is() {
        let mut app = app(Arc::new(Hello), channel());
        let (status, body) = call(&mut app, get_with(HANDSHAKE_PATH, Some("s3cret"))).await;
        assert_eq!(status, StatusCode::OK);
        let handshake: Handshake = serde_json::from_str(&body).unwrap();
        assert_eq!(handshake.manifest.id, "hello");
        assert_eq!(handshake.channel, CHANNEL_VERSION);
        assert!(handshake.routes);
    }

    #[tokio::test]
    async fn a_route_sees_the_actor_and_the_uri_the_daemon_resolved() {
        let mut app = app(Arc::new(Hello), channel());
        let request = axum::http::Request::builder()
            .uri("/who")
            .header(SECRET_HEADER, "s3cret")
            .header(
                ACTOR_HEADER,
                r#"{"kind":"agent","run_id":"r","node_id":"n"}"#,
            )
            .header(ORIGINAL_URI_HEADER, "/ext/hello/who")
            .body(Body::empty())
            .unwrap();
        let (status, body) = call(&mut app, request).await;
        assert_eq!(
            (status, body.as_str()),
            (StatusCode::OK, "agent /ext/hello/who")
        );
    }

    #[derive(Default, Clone)]
    struct Starts(Arc<std::sync::Mutex<Vec<std::path::PathBuf>>>);
    impl Extension for Starts {
        fn manifest(&self) -> Manifest {
            Manifest::new("starts", "Starts", "0.1.0")
        }
        fn start(&self, context: &ExtensionContext) {
            self.0.lock().unwrap().push(context.data_dir.clone());
        }
    }

    #[tokio::test]
    async fn the_extension_starts_once_when_the_daemon_says_so_never_before() {
        let starts = Starts::default();
        let mut app = app(Arc::new(starts.clone()), channel());
        let (_, _) = call(&mut app, get_with(HANDSHAKE_PATH, Some("s3cret"))).await;
        assert!(
            starts.0.lock().unwrap().is_empty(),
            "the handshake starts nothing"
        );
        for _ in 0..2 {
            let request = axum::http::Request::builder()
                .method("POST")
                .uri(START_PATH)
                .header(SECRET_HEADER, "s3cret")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"data_dir":"/data/starts"}"#))
                .unwrap();
            let (status, _) = call(&mut app, request).await;
            assert_eq!(status, StatusCode::NO_CONTENT);
        }
        assert_eq!(
            *starts.0.lock().unwrap(),
            [std::path::PathBuf::from("/data/starts")]
        );
    }

    #[tokio::test]
    async fn an_unknown_path_is_marked_as_no_route() {
        let mut app = app(Arc::new(Hello), channel());
        let response = app.call(get_with("/nope", Some("s3cret"))).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert!(response.headers().contains_key(NO_ROUTE_HEADER));
    }
}
