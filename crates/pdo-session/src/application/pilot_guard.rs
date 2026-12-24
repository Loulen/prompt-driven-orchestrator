//! The Garde de pilotage of a Session hébergée: the Operation its extension
//! named when it opened it, which the core asks, as it is written and before
//! its own, for every gesture that drives its terminal, and for ending it. A
//! refusal ends the gesture: a person it refuses gets nothing of the
//! terminal, not even a read-only view, and does not end the session.

use pdo_kernel::authorization::{authorize, Denied};
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation};

use crate::application::hosted::{CONFIGURE, RELAUNCH, TERMINATE, TYPE};
use crate::application::ports::{pilot_guard_of_session, RunProjects};

/// The gestures of a Session hébergée its Garde de pilotage is asked for,
/// beside opening its terminal and taking control of it. Laying a text writes
/// into its input; a new configuration, then a relaunch, drives its agent,
/// and a relaunch starts it under the caller's Droits; terminating it stops
/// what its starter runs there, which only who may drive it decides.
pub const PILOTING: [&str; 4] = [TYPE, CONFIGURE, RELAUNCH, TERMINATE];

/// Whether `actor` passes `guard`: always without one, else its answer, the
/// guard asked as the extension wrote it.
pub fn authorize_guard(
    host: &dyn ExtensionHost,
    actor: &Actor,
    guard: Option<&Operation>,
) -> Result<(), Denied> {
    match guard {
        Some(guard) => authorize(host, actor, guard),
        None => Ok(()),
    }
}

/// Whether `actor` may drive the terminal of `session` as far as its Garde de
/// pilotage goes: always for a session without one, else the guard's answer.
pub fn authorize_pilot(
    host: &dyn ExtensionHost,
    projects: &dyn RunProjects,
    actor: &Actor,
    session: &str,
) -> Result<(), Denied> {
    authorize_guard(
        host,
        actor,
        pilot_guard_of_session(projects, session).as_ref(),
    )
}
