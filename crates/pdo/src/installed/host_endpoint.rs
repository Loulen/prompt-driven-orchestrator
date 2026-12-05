//! The daemon's end of the extension -> daemon direction of the channel: one
//! socket for every installed extension, where the caller is named by its
//! secret, never by something it states (`HostEndpoint`, CONTEXT.md « Canal
//! d'extension »).
//!
//! In this version it answers who the secret names (`GET /whoami`); the calls
//! of the Hôte (authorize, publish, create a Run…) join it in the ticket that
//! carries the Hôte over the channel, behind the same check.

use std::collections::HashMap;
use std::os::unix::net::UnixListener as StdUnixListener;
use std::sync::{Arc, RwLock};

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Json, Router};
use pdo_extension_api::channel::{WhoAmI, SECRET_HEADER, WHOAMI_PATH};

/// Which extension each secret belongs to.
#[derive(Clone, Default)]
pub struct HostEndpoint {
    /// Secret -> the extension's id, `None` until its handshake was accepted:
    /// a process that is not yet an extension speaks for nobody.
    secrets: Arc<RwLock<HashMap<String, Option<String>>>>,
}

/// The extension a request was made by, once its secret was checked.
#[derive(Clone)]
struct Caller(#[allow(dead_code)] String);

impl HostEndpoint {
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
}
