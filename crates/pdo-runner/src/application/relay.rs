//! What a provided Runner needs from the daemon around it (CORE-388): its
//! API, which answers the calls the agents make from the Runner's sessions,
//! and the credentials of the git operations a cloned workspace makes.

use pdo_extension_api::Actor;

use super::BoxFuture;
use crate::domain::contract::{AgentCall, AgentReply};

/// The daemon's API, answering a call an agent made on a Runner: the same
/// identification, admission and authorization as a call made here.
pub trait AgentApi: Send + Sync {
    fn call(&self, call: AgentCall) -> BoxFuture<'static, AgentReply>;
}

/// The environment of a network git operation on `url` for `actor` (the
/// extensions' credentials), the push and the fetch of a Run's branch, the
/// clone of its repositories.
pub trait NetworkGit: Send + Sync {
    fn env(&self, url: &str, actor: Option<&Actor>, clone: bool) -> Vec<(String, String)>;
}

/// No credentials: git's own.
#[derive(Debug, Default, Clone, Copy)]
pub struct DaemonCredentials;

impl NetworkGit for DaemonCredentials {
    fn env(&self, _url: &str, _actor: Option<&Actor>, _clone: bool) -> Vec<(String, String)> {
        Vec::new()
    }
}
