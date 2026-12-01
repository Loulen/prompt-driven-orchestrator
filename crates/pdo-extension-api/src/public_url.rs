//! The instance's Public URL as an extension reads it (API 0.40): the address
//! at which people open this PDO, to write absolute links into the app.

use std::future::Future;
use std::pin::Pin;

/// The Public URL a host answers when it knows no other: the
/// [`NeutralHost`](crate::NeutralHost)'s, the default of
/// [`Host::public_url`](crate::Host::public_url), and the address of a daemon
/// on this machine, on the default port.
pub const DEFAULT_PUBLIC_URL: &str = "http://localhost:5272";

/// The answer of [`Host::public_url`](crate::Host::public_url): an origin,
/// `http(s)://host[:port]`, without a trailing `/`. Await it from a route or
/// a task; from a thread (`run_cli`), drive it with
/// `tokio::runtime::Handle::block_on`.
pub type PublicUrlRead = Pin<Box<dyn Future<Output = String> + Send>>;
