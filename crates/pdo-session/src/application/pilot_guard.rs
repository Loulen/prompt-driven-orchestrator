//! The Garde de pilotage of a Session hébergée: the Operation its extension
//! named when it opened it, which the core asks, as it is written and before
//! its own, for every gesture that drives its terminal, and for ending it. A
//! refusal ends the gesture: a person it refuses gets nothing of the
//! terminal, not even a read-only view, and does not end the session.

use pdo_kernel::authorization::{authorize, Denied};
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};

use crate::application::declared_wait::node_target;
use crate::application::hosted::{CONFIGURE, RELAUNCH, TERMINATE, TYPE};
use crate::application::ports::{pilot_guard_of_session, RunProjects};
use crate::domain::names::{session_run_session_name, HOSTED_NODE};
use crate::domain::set_aside::{RESUME, SET_ASIDE};

/// The gestures of a Session hébergée its Garde de pilotage is asked for,
/// beside opening its terminal and taking control of it. Laying a text writes
/// into its input; a new configuration, then a relaunch, drives its agent,
/// and a relaunch starts it under the caller's Droits; an answer that resumes
/// it is a text its agent reads; terminating it, or setting it aside, stops
/// what its starter runs there, which only who may drive it decides.
pub const PILOTING: [&str; 6] = [TYPE, CONFIGURE, RELAUNCH, RESUME, SET_ASIDE, TERMINATE];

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

/// Whether `actor` may write a text for the agent of the node `node_id` of the
/// Run `run_id`: the Operation `node` × `send_text` in its Run's Projets. The
/// agent of a Run de session is its session's: its Garde de pilotage, then
/// `session` × `type`, in its Projet.
pub async fn authorize_text(
    host: &dyn ExtensionHost,
    projects: &dyn RunProjects,
    actor: &Actor,
    run_id: &str,
    node_id: &str,
) -> Result<(), Denied> {
    let operation = if node_id == HOSTED_NODE {
        let session = session_run_session_name(run_id);
        authorize_pilot(host, projects, actor, &session)?;
        Operation::new(ResourceKind::Session, Verb::Action(TYPE.into()))
            .on(session.as_str())
            .in_projects(projects.projects_of_hosted(&session))
    } else {
        Operation::new(ResourceKind::Node, Verb::Action("send_text".into()))
            .on(node_target(run_id, node_id))
            .in_projects(projects.projects_of_run(run_id).await)
    };
    authorize(host, actor, &operation)
}
