//! The instance's session cap as an extension reads it: the bound on the
//! live sessions of the daemon's machine, the one its admission applies.

use std::future::Future;
use std::pin::Pin;

/// The answer of [`Host::session_cap`](crate::Host::session_cap): the
/// effective session cap (the stored setting, else `PDO_SESSION_CAP`, else
/// the core's default), `None` for a host that does not know it (the
/// default, the [`NeutralHost`](crate::NeutralHost)'s). Await it from a route
/// or a task; from a thread (`run_cli`), drive it with
/// `tokio::runtime::Handle::block_on`.
pub type SessionCapRead = Pin<Box<dyn Future<Output = Option<u32>> + Send>>;
