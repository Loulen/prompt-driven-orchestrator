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
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use pdo_extension_api::channel::{
    CallReply, CliReply, CliRequest, Handshake, StartRequest, ACTOR_HEADER, CALL_PATH,
    CHANNEL_VERSION, CLI_PATH, CONTROL_PREFIX, ENV_HOST_SOCKET, ENV_SECRET, HANDSHAKE_PATH,
    LISTEN_FD, NO_ROUTE_HEADER, ORIGINAL_URI_HEADER, SECRET_HEADER, START_PATH,
};
use pdo_extension_api::{
    Actor, CallRefused, CliInvocation, Extension, ExtensionCall, ExtensionContext, Host,
};

use crate::host::RemoteHost;

use crate::hooks;

/// Serve `extension` over the channel the daemon handed to this process, until
/// the daemon is gone. The one line of an extension's `main`.
///
/// Exits with a failure, saying why on the standard error, when the process
/// was not started by a daemon (no secret, no channel).
pub fn run(extension: impl Extension) -> ExitCode {
    run_built_for(extension, Some(pdo_extension_api::CONTRACT_VERSION))
}

/// [`run`], saying the extension was built for `contract` instead of the
/// Version de contrat of this kit (`None`: as a build from before the number
/// existed). For the tests that play an extension of another contract; an
/// extension's `main` calls [`run`].
#[doc(hidden)]
pub fn run_built_for(
    extension: impl Extension,
    contract: Option<pdo_extension_api::ContractVersion>,
) -> ExitCode {
    match serve(Arc::new(extension), contract) {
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
    /// The daemon's socket for this extension's calls to the Host, when the
    /// daemon named one.
    host: Option<Arc<dyn Host>>,
    /// The Version de contrat the handshake states.
    contract: Option<pdo_extension_api::ContractVersion>,
}

fn channel_from_env(
    contract: Option<pdo_extension_api::ContractVersion>,
) -> Result<Channel, String> {
    let secret = std::env::var(ENV_SECRET).map_err(|_| {
        format!(
            "{ENV_SECRET} is not set: this executable is an extension, started by a PDO daemon \
             that hands it its channel"
        )
    })?;
    let host = std::env::var(ENV_HOST_SOCKET)
        .ok()
        .map(|socket| Arc::new(RemoteHost::new(socket.into(), secret.clone())) as Arc<dyn Host>);
    Ok(Channel {
        secret,
        host,
        contract,
    })
}

fn serve(
    extension: Arc<dyn Extension>,
    contract: Option<pdo_extension_api::ContractVersion>,
) -> Result<(), String> {
    let channel = channel_from_env(contract)?;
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
    let handshake = handshake(extension.as_ref(), routes.is_some(), channel.contract);
    let hook_routes = hooks::router(&extension, &declared);
    let started = Arc::new(AtomicBool::new(false));
    let host = channel.host.clone();
    let cli_extension = extension.clone();
    let call_extension = extension.clone();
    let control = Router::new()
        .route(
            CLI_PATH,
            post(move |Json(request): Json<CliRequest>| {
                let extension = cli_extension.clone();
                async move { Json(run_cli(extension, request).await) }
            }),
        )
        .route(
            CALL_PATH,
            post(move |Json(call): Json<ExtensionCall>| {
                let extension = call_extension.clone();
                async move { Json(answer_call(extension, call).await) }
            }),
        )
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
                        let mut context = ExtensionContext::new(request.data_dir);
                        if let Some(host) = host {
                            context = context.with_host(host);
                        }
                        // `start` may block on the Host (a blocking round trip):
                        // off the async workers.
                        let _ =
                            tokio::task::spawn_blocking(move || extension.start(&context)).await;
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

fn handshake(
    extension: &dyn Extension,
    routes: bool,
    contract: Option<pdo_extension_api::ContractVersion>,
) -> Handshake {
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
        skills: extension.skills(),
        hooks: extension.hooks().map(|set| set.to_vec()),
        contract,
    }
}

/// `pdo ext <id> …`: the extension's `run_cli`, on a blocking thread as the
/// daemon runs a compiled one. A panic is the exit code `1`.
async fn run_cli(extension: Arc<dyn Extension>, request: CliRequest) -> CliReply {
    let failed = |why: &str| CliReply {
        code: 1,
        stdout: String::new(),
        stderr: BASE64.encode(format!("{why}\n")),
    };
    let Ok(stdin) = BASE64.decode(request.stdin.as_bytes()) else {
        return failed("the standard input is not base64");
    };
    let mut invocation = CliInvocation::new(request.args, stdin, request.actor);
    if let Some(cwd) = request.cwd {
        invocation = invocation.with_cwd(cwd);
    }
    let answered = tokio::task::spawn_blocking(move || {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            extension.run_cli(&invocation)
        }))
    })
    .await;
    match answered {
        Ok(Ok(output)) => CliReply {
            code: output.code,
            stdout: BASE64.encode(&output.stdout),
            stderr: BASE64.encode(&output.stderr),
        },
        _ => failed("the extension failed to run its command line"),
    }
}

/// An Appel entre Extensions this extension is the callee of.
async fn answer_call(extension: Arc<dyn Extension>, call: ExtensionCall) -> CallReply {
    let answered = tokio::task::spawn_blocking(move || {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| extension.on_call(&call)))
    })
    .await;
    match answered {
        Ok(Ok(answer)) => answer,
        _ => Err(CallRefused::failed("the extension failed to answer")),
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
            host: None,
            contract: Some(pdo_extension_api::CONTRACT_VERSION),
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

    struct Talks;
    impl Extension for Talks {
        fn manifest(&self) -> Manifest {
            Manifest::new("talks", "Talks", "0.1.0")
        }
        fn cli(&self) -> Option<pdo_extension_api::CliSpec> {
            Some(pdo_extension_api::CliSpec::new("talks"))
        }
        fn run_cli(&self, invocation: &CliInvocation) -> pdo_extension_api::CliOutput {
            match invocation.args.first().map(String::as_str) {
                Some("panic") => panic!("no"),
                _ => pdo_extension_api::CliOutput::failure(3, invocation.stdin.clone())
                    .with_stdout(invocation.args.join(" ")),
            }
        }
        fn skills(&self) -> Vec<pdo_extension_api::ExtensionSkill> {
            vec![pdo_extension_api::ExtensionSkill::new(
                "s",
                "---\nname: s\n---\n",
            )]
        }
        fn on_call(&self, call: &ExtensionCall) -> Result<serde_json::Value, CallRefused> {
            match call.name.as_str() {
                "echo" => Ok(serde_json::json!({ "from": call.caller, "got": call.payload })),
                "boom" => panic!("no"),
                other => Err(CallRefused::unknown(other)),
            }
        }
    }

    fn post_json(path: &str, body: serde_json::Value) -> axum::http::Request<Body> {
        axum::http::Request::builder()
            .method("POST")
            .uri(path)
            .header(SECRET_HEADER, "s3cret")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    }

    #[tokio::test]
    async fn the_handshake_carries_the_command_line_and_the_skills() {
        let mut app = app(Arc::new(Talks), channel());
        let (_, body) = call(&mut app, get_with(HANDSHAKE_PATH, Some("s3cret"))).await;
        let handshake: Handshake = serde_json::from_str(&body).unwrap();
        assert_eq!(handshake.cli.unwrap().summary, "talks");
        assert_eq!(handshake.skills[0].name, "s");
    }

    #[tokio::test]
    async fn a_command_runs_with_its_bytes_and_its_exit_code() {
        let mut app = app(Arc::new(Talks), channel());
        let request = post_json(
            CLI_PATH,
            serde_json::json!({
                "args": ["a", "b"], "stdin": BASE64.encode(b"in\xff"),
                "actor": { "kind": "local_operator" }, "cwd": null,
            }),
        );
        let (status, body) = call(&mut app, request).await;
        assert_eq!(status, StatusCode::OK);
        let reply: CliReply = serde_json::from_str(&body).unwrap();
        assert_eq!(reply.code, 3);
        assert_eq!(BASE64.decode(&reply.stdout).unwrap(), b"a b");
        assert_eq!(BASE64.decode(&reply.stderr).unwrap(), b"in\xff");

        let request = post_json(
            CLI_PATH,
            serde_json::json!({
                "args": ["panic"], "stdin": "", "actor": { "kind": "local_operator" }, "cwd": null,
            }),
        );
        let (_, body) = call(&mut app, request).await;
        let reply: CliReply = serde_json::from_str(&body).unwrap();
        assert_eq!(reply.code, 1, "a panic is exit 1");
    }

    #[tokio::test]
    async fn a_call_is_answered_refused_or_failed() {
        let mut app = app(Arc::new(Talks), channel());
        let ask = |name: &str| {
            post_json(
                CALL_PATH,
                serde_json::json!({
                    "caller": "other", "actor": { "kind": "local_operator" },
                    "name": name, "payload": 7,
                }),
            )
        };
        let (_, body) = call(&mut app, ask("echo")).await;
        let reply: CallReply = serde_json::from_str(&body).unwrap();
        assert_eq!(
            reply.unwrap(),
            serde_json::json!({ "from": "other", "got": 7 })
        );
        let (_, body) = call(&mut app, ask("nope")).await;
        let reply: CallReply = serde_json::from_str(&body).unwrap();
        assert_eq!(reply.unwrap_err().reason, "unknown_call");
        let (_, body) = call(&mut app, ask("boom")).await;
        let reply: CallReply = serde_json::from_str(&body).unwrap();
        assert_eq!(reply.unwrap_err().status, 502);
        // Without the secret, nothing answers.
        let mut request = ask("echo");
        request.headers_mut().remove(SECRET_HEADER);
        let (status, _) = call(&mut app, request).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn an_unknown_path_is_marked_as_no_route() {
        let mut app = app(Arc::new(Hello), channel());
        let response = app.call(get_with("/nope", Some("s3cret"))).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert!(response.headers().contains_key(NO_ROUTE_HEADER));
    }
}
