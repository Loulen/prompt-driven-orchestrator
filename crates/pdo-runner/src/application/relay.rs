//! What a provided Runner needs from the daemon around it (CORE-388): its
//! API, which answers the calls the agents make from the Runner's sessions,
//! and the credentials of the git operations a cloned workspace makes.

use pdo_extension_api::{Actor, AssignmentRequest};
use pdo_kernel::extension_host::{GitAddress, GitCredentials};

use super::BoxFuture;
use crate::domain::contract::{AgentCall, AgentReply};

/// The daemon's API, answering a call an agent made on a Runner: the same
/// identification, admission and authorization as a call made here.
pub trait AgentApi: Send + Sync {
    fn call(&self, call: AgentCall) -> BoxFuture<'static, AgentReply>;
}

/// For whom the git operations of a Run are made: its creator, in the Projet
/// it was launched in. Kept as one value wherever the daemon knows a Run, so
/// that neither goes without the other.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunOwner {
    /// `None` for a Run nobody is known to have created.
    pub actor: Option<Actor>,
    /// `None` for a Run in no Projet.
    pub project: Option<String>,
}

impl RunOwner {
    /// The owner of the Run `request` asks a Runner for.
    pub fn of(request: &AssignmentRequest) -> Self {
        Self {
            actor: request.actor.clone(),
            project: request.project_id.clone(),
        }
    }

    /// What `known` says, field by field: what it leaves unsaid stays.
    pub(crate) fn learn(&mut self, known: RunOwner) {
        self.actor = known.actor.or(self.actor.take());
        self.project = known.project.or(self.project.take());
    }
}

/// The credentials of a network git operation on `address` for the Run of
/// `owner` (the extensions', else the daemon's): the push and the fetch of
/// its branch, which the daemon's git makes, or the `clone` of its
/// repositories, which the Runner makes from the address as written. `url` is
/// the one git is given when no variable comes with it.
pub trait NetworkGit: Send + Sync {
    /// Its credentials, with whose they are and the hint its refusal ends
    /// with.
    fn credentials(
        &self,
        url: &str,
        address: &GitAddress,
        owner: &RunOwner,
        clone: bool,
    ) -> GitCredentials;
}

/// No credentials: git's own.
#[derive(Debug, Default, Clone, Copy)]
pub struct DaemonCredentials;

impl NetworkGit for DaemonCredentials {
    fn credentials(&self, _: &str, _: &GitAddress, _: &RunOwner, _clone: bool) -> GitCredentials {
        GitCredentials::daemon()
    }
}
