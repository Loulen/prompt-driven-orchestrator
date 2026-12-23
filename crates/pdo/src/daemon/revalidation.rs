//! The `ETag` of the files the browser revalidates on every load: the page,
//! the shared modules, and the interface bundles the extensions serve under
//! `/ext/<id>`. They go out with `Cache-Control: no-cache`, which asks the
//! browser to check its copy before using it; without a validator it had
//! nothing to check with, and downloaded each of them again in full.
//!
//! A layer rather than a rule of each route: an extension that says
//! `no-cache` and nothing else gets it without a change. It sits **inside**
//! the compression, so the tag is drawn from the plain bytes and a `304` costs
//! no gzip. It leaves alone an answer that carries its own `ETag`, a stream
//! (its size is not known), and what is not a file of an interface: an API's
//! JSON says what it wants of a cache by itself.

use axum::body::{Body, HttpBody};
use axum::extract::Request;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use pdo_platform::domain::page_validator;

/// Above this, a file is served as it is: it is not read whole for a tag.
const MAX_FILE: u64 = 16 * 1024 * 1024;

/// The types of the files an interface is made of.
const INTERFACE_TYPES: &[&str] = &[
    "text/html",
    "text/javascript",
    "application/javascript",
    "text/css",
    "image/svg+xml",
];

/// The layer: tags the answer, or answers `304` to a browser that holds it.
pub(super) async fn revalidate(request: Request, next: Next) -> Response {
    let read = request.method() == Method::GET;
    let held = request.headers().get(header::IF_NONE_MATCH).cloned();
    let response = next.run(request).await;
    if !read || response.status() != StatusCode::OK || !to_revalidate(response.headers()) {
        return response;
    }
    if !matches!(response.body().size_hint().exact(), Some(size) if size <= MAX_FILE) {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let Ok(content) = axum::body::to_bytes(body, MAX_FILE as usize).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let etag = page_validator::etag(&content);
    if let Ok(value) = HeaderValue::from_str(&etag) {
        parts.headers.insert(header::ETAG, value);
    }
    let held = held.as_ref().and_then(|held| held.to_str().ok());
    if held.is_some_and(|held| page_validator::not_modified(held, &etag)) {
        parts.status = StatusCode::NOT_MODIFIED;
        parts.headers.remove(header::CONTENT_LENGTH);
        return Response::from_parts(parts, Body::empty());
    }
    Response::from_parts(parts, Body::from(content))
}

/// Whether the answer is a file of an interface that asks to be revalidated
/// and brings nothing to do it with.
fn to_revalidate(headers: &HeaderMap) -> bool {
    let text = |name| {
        headers
            .get(name)
            .and_then(|v: &HeaderValue| v.to_str().ok())
    };
    let kind = text(header::CONTENT_TYPE).unwrap_or_default();
    let kind = kind.split(';').next().unwrap_or_default().trim();
    text(header::CACHE_CONTROL) == Some("no-cache")
        && !headers.contains_key(header::ETAG)
        && INTERFACE_TYPES.contains(&kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::get;
    use axum::Router;
    use tower::util::ServiceExt;

    type Headers = [(header::HeaderName, &'static str); 2];

    fn file(kind: &'static str, cache: &'static str) -> Headers {
        [(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, cache)]
    }

    fn app() -> Router {
        Router::new()
            .route(
                "/bundle.js",
                get(|| async { (file("text/javascript; charset=utf-8", "no-cache"), "one") }),
            )
            .route(
                "/hashed.js",
                get(|| async { (file("text/javascript", "public, immutable"), "one") }),
            )
            .route(
                "/api",
                get(|| async { (file("application/json", "no-cache"), "{}") }),
            )
            .route(
                "/tagged.js",
                get(|| async {
                    let own = [(header::ETAG, "\"own\"")];
                    (own, file("text/javascript", "no-cache"), "one")
                }),
            )
            .layer(axum::middleware::from_fn(revalidate))
    }

    async fn ask(method: Method, path: &str, held: Option<&str>) -> Response {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(held) = held {
            request = request.header(header::IF_NONE_MATCH, held);
        }
        app()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    async fn text(response: Response) -> String {
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX);
        String::from_utf8(bytes.await.unwrap().to_vec()).unwrap()
    }

    #[tokio::test]
    async fn a_file_to_revalidate_is_tagged_then_answered_304_without_its_body() {
        let first = ask(Method::GET, "/bundle.js", None).await;
        assert_eq!(first.status(), StatusCode::OK);
        let tag = first.headers()[header::ETAG].to_str().unwrap().to_string();
        assert_eq!(tag, page_validator::etag(b"one"));
        assert_eq!(text(first).await, "one");

        let again = ask(Method::GET, "/bundle.js", Some(&tag)).await;
        assert_eq!(again.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(again.headers()[header::ETAG], tag.as_str());
        assert_eq!(again.headers()[header::CACHE_CONTROL], "no-cache");
        assert_eq!(text(again).await, "");

        let stale = ask(Method::GET, "/bundle.js", Some("W/\"other\"")).await;
        assert_eq!(stale.status(), StatusCode::OK);
        assert_eq!(text(stale).await, "one");
    }

    #[tokio::test]
    async fn a_hashed_file_an_api_answer_and_a_head_are_left_alone() {
        for path in ["/hashed.js", "/api"] {
            let response = ask(Method::GET, path, Some("*")).await;
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert!(!response.headers().contains_key(header::ETAG), "{path}");
        }
        let head = ask(Method::HEAD, "/bundle.js", None).await;
        assert!(!head.headers().contains_key(header::ETAG));
    }

    #[tokio::test]
    async fn an_answer_with_its_own_tag_keeps_it() {
        let response = ask(Method::GET, "/tagged.js", None).await;
        assert_eq!(response.headers()[header::ETAG], "\"own\"");
    }
}
