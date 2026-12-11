//! The instance's session cap as an extension reads it: the bound on the
//! live sessions of the daemon's machine, the one its admission applies.

use std::future::Future;
use std::pin::Pin;

/// The answer of [`Host::session_cap`](crate::Host::session_cap): the
/// effective session cap, the bound on the live sessions of the daemon's
/// machine that its admission applies (the stored setting `session_cap`,
/// Settings or `pdo settings set`, else `PDO_SESSION_CAP`, else the core's
/// default). Read again at each call: a changed setting is answered at the
/// next one, so do not keep it. Read-only: the settings API writes it.
/// `None` for a host that does not know it (the default, the
/// [`NeutralHost`](crate::NeutralHost)'s, a daemon that has not wired its
/// settings yet). The daemon reads it on its own runtime: await it from a
/// route, a task, or a runtime of the extension's own.
pub type SessionCapRead = Pin<Box<dyn Future<Output = Option<u32>> + Send>>;
