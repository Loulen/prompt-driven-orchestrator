//! The Appel entre Extensions (API 0.53, CONTEXT.md « Appel entre Extensions »):
//! an extension asks another, by its id, for something it named, with a JSON
//! payload, and reads a JSON answer. The two never talk directly: the Host
//! relays ([`Host::call_extension`](crate::Host::call_extension)), whether the
//! callee is compiled into the daemon or installed, and the callee learns who
//! calls ([`ExtensionCall::caller`]).

use std::fmt;
use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Actor;

/// The refusal reason of a call to an extension that is not there (not
/// registered, or removed meanwhile): status `404`.
pub const CALL_EXTENSION_ABSENT: &str = "extension_absent";
/// The refusal reason of a call the callee does not answer to: status `404`.
pub const CALL_UNKNOWN: &str = "unknown_call";
/// The refusal reason of a callee that failed (panicked, answered nonsense,
/// or its process is down): status `502`.
pub const CALL_FAILED: &str = "call_failed";
/// The refusal reason of a host that relays no call (the
/// [`NeutralHost`](crate::NeutralHost), a daemon stopping): status `503`.
pub const CALL_UNAVAILABLE: &str = "unavailable";

/// One call, as the callee's [`Extension::on_call`](crate::Extension::on_call)
/// receives it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ExtensionCall {
    /// The id of the extension that calls, named by the core (a compiled
    /// extension's own id, an installed one's secret), never by the caller.
    pub caller: String,
    /// On behalf of whom the caller makes the call.
    pub actor: Actor,
    /// What the caller asks for, a name the callee chose (`summary`).
    pub name: String,
    pub payload: Value,
}

impl ExtensionCall {
    pub fn new(
        caller: impl Into<String>,
        actor: Actor,
        name: impl Into<String>,
        payload: Value,
    ) -> Self {
        Self {
            caller: caller.into(),
            actor,
            name: name.into(),
            payload,
        }
    }
}

/// Why a call has no answer: a status, a stable `reason`
/// ([`CALL_EXTENSION_ABSENT`], [`CALL_UNKNOWN`], [`CALL_FAILED`],
/// [`CALL_UNAVAILABLE`], or one the callee chose) and a message a person
/// reads. A callee refuses with [`CallRefused::new`] and its own reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CallRefused {
    pub status: u16,
    pub reason: String,
    pub message: String,
}

impl CallRefused {
    pub fn new(status: u16, reason: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            reason: reason.into(),
            message: message.into(),
        }
    }

    /// `404`: the callee does not answer to the call `name`.
    pub fn unknown(name: &str) -> Self {
        Self::new(404, CALL_UNKNOWN, format!("no call `{name}` here"))
    }

    /// `404`: no extension `id`.
    pub fn absent(id: &str) -> Self {
        Self::new(
            404,
            CALL_EXTENSION_ABSENT,
            format!("no extension `{id}` is there to answer"),
        )
    }

    /// `502`: the callee failed.
    pub fn failed(message: impl Into<String>) -> Self {
        Self::new(502, CALL_FAILED, message)
    }

    /// `503`: this host relays no call.
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(503, CALL_UNAVAILABLE, message)
    }
}

impl fmt::Display for CallRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({}, {})", self.message, self.reason, self.status)
    }
}

impl std::error::Error for CallRefused {}

/// The answer of [`Host::call_extension`](crate::Host::call_extension): the
/// callee's JSON, or why there is none. Await it from a route or a task.
pub type ExtensionCalling = Pin<Box<dyn Future<Output = Result<Value, CallRefused>> + Send>>;

/// The answer of a host that relays no call: the default of
/// [`Host::call_extension`](crate::Host::call_extension).
pub(crate) fn no_relay() -> ExtensionCalling {
    Box::pin(std::future::ready(Err(CallRefused::unavailable(
        "this host relays no call between extensions",
    ))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_reads_back_what_it_wrote() {
        let refused = CallRefused::absent("ghost");
        let wire = serde_json::to_value(&refused).unwrap();
        assert_eq!(wire["reason"], "extension_absent");
        assert_eq!(
            serde_json::from_value::<CallRefused>(wire).unwrap(),
            refused
        );
        assert_eq!(CallRefused::unknown("x").status, 404);
        assert_eq!(CallRefused::failed("boom").status, 502);
    }
}
