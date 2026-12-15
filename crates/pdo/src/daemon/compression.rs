//! The compression of the daemon's answers (CORE-516): gzip, for every client
//! that sends `Accept-Encoding: gzip` (the browsers); a client that sends none
//! (the `pdo` CLI) gets its answers as before.
//!
//! The **outermost** layer of the app, around the contexts, the SPA and the
//! extensions' routes alike: the layers inside must still see plain bodies
//! (the guard of a Run's reads rewrites an answer's body), so it runs last on
//! the way out. tower-http's default predicate leaves alone the small bodies,
//! the images (SVG aside), the event streams and an answer that already
//! carries a `Content-Encoding` (an extension that compresses its own); the
//! zip archives the daemon serves (artifacts, skills, documents) are already
//! compressed and stay as they are.

use tower_http::compression::predicate::{And, NotForContentType};
use tower_http::compression::{CompressionLayer, DefaultPredicate, Predicate};

/// What decides whether an answer is compressed.
type Compressible = And<DefaultPredicate, NotForContentType>;

/// The layer that gzips an answer for a client that accepts it.
pub(super) fn compression() -> CompressionLayer<Compressible> {
    CompressionLayer::new()
        .gzip(true)
        .compress_when(DefaultPredicate::new().and(NotForContentType::const_new("application/zip")))
}
