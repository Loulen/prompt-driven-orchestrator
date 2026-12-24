//! The **Plancher imposé** of the Sandbox: the least isolation an extension
//! imposes on the Runs the embedded Runner executes.

use serde::{Deserialize, Serialize};

/// The least isolation an extension imposes with
/// [`Host::impose_sandbox`](crate::Host::impose_sandbox), ordered from the
/// lowest to the highest: when several extensions impose one, the highest
/// holds. `impose_sandbox(None)` lifts the caller's own.
///
/// It bears on the **placement** of a Run on the embedded Runner, from then
/// on: never on a Run already there, on a provided Runner, nor on a session
/// outside a Run. A Run that chose no mode is raised to it when it lands
/// there; one that chose `off` is not taken there and waits for a provided
/// Runner ([`AssignmentRequest::embedded_excluded`](crate::AssignmentRequest::embedded_excluded)).
///
/// The core keeps it until the extension lifts it, is removed, or the daemon
/// stops: pose it in each [`Extension::start`](crate::Extension::start). An
/// extension compiled in is started before any Run is placed; an installed
/// one shortly after the daemon, which places Runs meanwhile.
///
/// One rung today. The staging profiles are not rungs: they say what a
/// Sandbox contains, none isolates more than another, so any of them meets
/// the floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SandboxFloor {
    /// In a Sandbox, whatever its staging profile: never on the host.
    Sandboxed,
}
