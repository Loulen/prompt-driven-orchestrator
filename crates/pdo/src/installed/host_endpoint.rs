//! The daemon's end of the extension -> daemon direction of the channel: one
//! socket for every installed extension, where the caller is named by its
//! secret, never by something it states (`HostEndpoint`, CONTEXT.md « Canal
//! d'extension »).
//!
//! It answers who the secret names (`GET /whoami`) and every method of the
//! Hôte (`POST /host/call`, `host_calls.rs`), behind the same check: the
//! method runs on the Host of the extension the secret names.

use std::collections::HashMap;
use std::os::unix::net::UnixListener as StdUnixListener;
use std::sync::{Arc, RwLock};

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use pdo_extension_api::channel::host::{HostCall, HOST_CALL_PATH};
use pdo_extension_api::channel::{WhoAmI, SECRET_HEADER, WHOAMI_PATH};
use pdo_kernel::extension_host::Extensions;

use super::host_calls;
use super::sandbox_floors::SandboxFloors;

/// Which extension each secret belongs to.
#[derive(Clone, Default)]
pub struct HostEndpoint {
    /// The registry whose Hosts answer the calls.
    extensions: Extensions,
    /// What their `impose_sandbox` poses, kept for the next daemon.
    pub(super) floors: SandboxFloors,
    /// Secret -> the extension's id, `None` until its handshake was accepted:
    /// a process that is not yet an extension speaks for nobody.
    secrets: Arc<RwLock<HashMap<String, Option<String>>>>,
}

/// The extension a request was made by, once its secret was checked.
#[derive(Clone)]
struct Caller(String);

impl HostEndpoint {
    /// The endpoint of the extensions registered in `extensions`.
    pub fn new(extensions: Extensions) -> Self {
        Self {
            floors: SandboxFloors::new(extensions.clone()),
            extensions,
            secrets: Arc::default(),
        }
    }

    /// Know `secret`, which names nobody yet.
    pub fn admit(&self, secret: &str) {
        self.write().insert(secret.to_string(), None);
    }

    /// `secret` is the extension `id`'s.
    pub fn name(&self, secret: &str, id: &str) {
        self.write()
            .insert(secret.to_string(), Some(id.to_string()));
    }

    /// Stop honouring `secret`.
    pub fn forget(&self, secret: &str) {
        self.write().remove(secret);
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, HashMap<String, Option<String>>> {
        self.secrets.write().unwrap_or_else(|e| e.into_inner())
    }

    fn caller(&self, secret: &str) -> Result<String, StatusCode> {
        let secrets = self.secrets.read().unwrap_or_else(|e| e.into_inner());
        match secrets.get(secret) {
            Some(Some(id)) => Ok(id.clone()),
            // A process whose handshake is not accepted yet.
            Some(None) => Err(StatusCode::CONFLICT),
            None => Err(StatusCode::UNAUTHORIZED),
        }
    }

    /// The routes of the endpoint, behind the secret.
    pub fn router(&self) -> Router {
        Router::new()
            .route(WHOAMI_PATH, get(whoami))
            .route(HOST_CALL_PATH, post(host_call))
            .with_state(self.clone())
            .layer(middleware::from_fn_with_state(self.clone(), identify))
    }

    /// Serve the endpoint on `listener` for as long as the daemon runs.
    pub fn serve(&self, listener: StdUnixListener) -> std::io::Result<()> {
        listener.set_nonblocking(true)?;
        let listener = tokio::net::UnixListener::from_std(listener)?;
        let router = self.router();
        tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, router).await {
                tracing::error!("the extensions' host endpoint stopped: {e}");
            }
        });
        Ok(())
    }
}

async fn identify(
    State(endpoint): State<HostEndpoint>,
    mut request: Request,
    next: Next,
) -> Response {
    let secret = request
        .headers_mut()
        .remove(SECRET_HEADER)
        .and_then(|v| v.to_str().ok().map(str::to_owned))
        .unwrap_or_default();
    match endpoint.caller(&secret) {
        Ok(id) => {
            request.extensions_mut().insert(Caller(id));
            next.run(request).await
        }
        Err(status) => status.into_response(),
    }
}

/// One method of the Host, run for the extension the secret names.
async fn host_call(
    State(endpoint): State<HostEndpoint>,
    Extension(Caller(id)): Extension<Caller>,
    Json(call): Json<HostCall>,
) -> Response {
    let imposes = matches!(call, HostCall::ImposeSandbox { .. });
    let answer = host_calls::run(endpoint.extensions.host_of(&id), call).await;
    if imposes {
        endpoint.floors.keep(&id);
    }
    match answer {
        Ok(answer) => Json(answer).into_response(),
        Err(why) => (StatusCode::INTERNAL_SERVER_ERROR, why).into_response(),
    }
}

async fn whoami(Extension(Caller(id)): Extension<Caller>) -> Json<WhoAmI> {
    Json(WhoAmI { id })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use tower::util::ServiceExt;

    async fn ask(endpoint: &HostEndpoint, secret: Option<&str>) -> (StatusCode, String) {
        let mut request = axum::http::Request::builder().uri(WHOAMI_PATH);
        if let Some(secret) = secret {
            request = request.header(SECRET_HEADER, secret);
        }
        let response = endpoint
            .router()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn a_caller_is_named_by_its_secret_alone() {
        let endpoint = HostEndpoint::default();
        endpoint.admit("one");
        endpoint.name("one", "alpha");
        endpoint.admit("two");
        endpoint.name("two", "beta");
        assert_eq!(
            ask(&endpoint, Some("one")).await,
            (StatusCode::OK, r#"{"id":"alpha"}"#.into())
        );
        assert_eq!(
            ask(&endpoint, Some("two")).await,
            (StatusCode::OK, r#"{"id":"beta"}"#.into())
        );
    }

    #[tokio::test]
    async fn an_unknown_or_missing_secret_speaks_for_nobody() {
        let endpoint = HostEndpoint::default();
        endpoint.admit("one");
        endpoint.name("one", "alpha");
        assert_eq!(
            ask(&endpoint, Some("guess")).await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(ask(&endpoint, None).await.0, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn a_process_whose_handshake_is_not_accepted_speaks_for_nobody() {
        let endpoint = HostEndpoint::default();
        endpoint.admit("one");
        assert_eq!(ask(&endpoint, Some("one")).await.0, StatusCode::CONFLICT);
        endpoint.name("one", "alpha");
        endpoint.forget("one");
        assert_eq!(
            ask(&endpoint, Some("one")).await.0,
            StatusCode::UNAUTHORIZED
        );
    }

    // ---- the whole Host, over a real socket, through the kit's RemoteHost ----

    use pdo_extension_api::{
        Actor, CallRefused, Extension, ExtensionCall, Host, Manifest, NewRun, Operation,
        ResourceKind, Verb,
    };

    /// Answers `who` with the caller the core named; refuses everything on
    /// the Operation `delete` of a Run with a reason and no sentence.
    struct Peer(&'static str);
    impl Extension for Peer {
        fn manifest(&self) -> Manifest {
            Manifest::new(self.0, self.0, "0.0.0")
        }
        fn authorize(&self, _actor: &Actor, op: &Operation) -> pdo_extension_api::Authorization {
            if op.verb == Verb::Delete {
                pdo_extension_api::Authorization::deny("no deleting")
            } else {
                pdo_extension_api::Authorization::Allow
            }
        }
        fn on_call(&self, call: &ExtensionCall) -> Result<serde_json::Value, CallRefused> {
            Ok(serde_json::json!({ "caller": call.caller, "me": self.0 }))
        }
    }

    /// A socket the endpoint serves, and the Host of the extension `alpha`
    /// (secret `one`) over it.
    async fn over_a_socket() -> (HostEndpoint, std::sync::Arc<dyn Host>, tempfile::TempDir) {
        let extensions =
            Extensions::register(vec![Box::new(Peer("alpha")), Box::new(Peer("beta"))]).unwrap();
        let endpoint = HostEndpoint::new(extensions);
        endpoint.admit("one");
        endpoint.name("one", "alpha");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("host.sock");
        endpoint
            .serve(StdUnixListener::bind(&path).unwrap())
            .unwrap();
        (endpoint, pdo_extension_kit::remote_host(path, "one"), dir)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_host_answers_over_the_socket_as_it_does_in_process() {
        let (_endpoint, host, _dir) = over_a_socket().await;
        tokio::task::spawn_blocking({
            let host = host.clone();
            move || {
                let read = Operation::new(ResourceKind::Run, Verb::Read);
                assert!(host.authorize(&Actor::LocalOperator, &read).is_allowed());
                let delete = Operation::new(ResourceKind::Run, Verb::Delete);
                assert_eq!(
                    host.authorize(&Actor::LocalOperator, &delete),
                    pdo_extension_api::Authorization::deny("no deleting"),
                    "the reason comes back, and no sentence is invented"
                );
                assert_eq!(host.catalogue(), pdo_extension_api::core_resources());
                assert_eq!(host.project_name("p"), None);
            }
        })
        .await
        .unwrap();
        // Unplugged services answer as they do for a compiled extension.
        let refused = host
            .create_run(&Actor::LocalOperator, NewRun::new("p", "go"))
            .await
            .unwrap_err();
        assert_eq!(refused.status, 503);
        assert_eq!(host.run_cost("r").await, None);
        assert_eq!(
            host.runs(
                &Actor::LocalOperator,
                pdo_extension_api::RunPeriod::new("a", "b")
            )
            .await
            .unwrap_err()
            .status,
            503
        );
        assert_eq!(
            host.open_session(
                &Actor::LocalOperator,
                pdo_extension_api::OpenSession::shell("s")
            )
            .await
            .unwrap_err()
            .status,
            503
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_callee_learns_who_calls_from_the_secret_never_from_the_caller() {
        let (endpoint, host, _dir) = over_a_socket().await;
        endpoint.admit("two");
        endpoint.name("two", "beta");
        let other = pdo_extension_kit::remote_host(_dir.path().join("host.sock"), "two");
        let answer = host
            .call_extension(&Actor::LocalOperator, "beta", "x", serde_json::json!(1))
            .await
            .unwrap();
        assert_eq!(
            answer,
            serde_json::json!({ "caller": "alpha", "me": "beta" })
        );
        let answer = other
            .call_extension(&Actor::LocalOperator, "alpha", "x", serde_json::json!(1))
            .await
            .unwrap();
        assert_eq!(
            answer,
            serde_json::json!({ "caller": "beta", "me": "alpha" })
        );
        let absent = host
            .call_extension(&Actor::LocalOperator, "ghost", "x", serde_json::Value::Null)
            .await
            .unwrap_err();
        assert_eq!(absent.reason, "extension_absent");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_call_without_the_right_secret_or_after_removal_fails_cleanly() {
        let (endpoint, _host, dir) = over_a_socket().await;
        let guess = pdo_extension_kit::remote_host(dir.path().join("host.sock"), "guess");
        let removed = pdo_extension_kit::remote_host(dir.path().join("host.sock"), "one");
        endpoint.forget("one");
        for host in [guess, removed] {
            let refused = host
                .call_extension(&Actor::LocalOperator, "beta", "x", serde_json::Value::Null)
                .await
                .unwrap_err();
            assert_eq!(refused.status, 503, "{refused}");
            let host2 = host.clone();
            let authorized = tokio::task::spawn_blocking(move || {
                host2.authorize(
                    &Actor::LocalOperator,
                    &Operation::new(ResourceKind::Run, Verb::Read),
                )
            })
            .await
            .unwrap();
            assert!(!authorized.is_allowed());
        }
    }
}
