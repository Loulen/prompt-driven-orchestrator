//! What an extension opens a Session hébergée with: its key, its agent, where
//! it works, its Projet and its Garde de pilotage.

use serde::{Deserialize, Serialize};

use crate::{HostedConfig, HostedKind, Operation};

/// Where a Session hébergée works.
///
/// A folder of the daemon's machine ([`Path`](Self::Path), [`Home`](Self::Home),
/// [`ProjectRepo`](Self::ProjectRepo)) is used as it is: the core writes nothing
/// in it. Under an imposed Sandbox floor
/// ([`Host::impose_sandbox`](crate::Host::impose_sandbox)), or on a provided
/// Runner, no folder of the daemon's machine is given: `Path` is refused with
/// its reason ([`Host::hosted_path_refused`](crate::Host::hosted_path_refused)
/// tells in advance), `ProjectRepo` becomes a copy of that repository at its
/// default branch, and `Home` an empty folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum HostedFolder {
    /// An absolute path to an existing folder.
    Path { path: String },
    /// The primary repository of the session's Projet.
    ProjectRepo,
    /// The home folder of the daemon's user.
    Home,
    /// A copy of a repository of the session's Projet, on a branch of its own
    /// (contract 1.13).
    RepositoryCopy {
        /// The repository, one of the Projet; its primary one when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repository: Option<String>,
        /// The branch its own starts from; the repository's default branch
        /// when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
    },
    /// An empty folder of its own, without repository (contract 1.13).
    Empty,
    /// None chosen (contract 1.13): [`ProjectRepo`](Self::ProjectRepo) in a
    /// Projet that has a repository, else [`Home`](Self::Home). The session
    /// opened says which.
    #[default]
    Unset,
}

impl HostedFolder {
    /// A copy of the primary repository of the session's Projet, starting from
    /// `branch`.
    pub fn copy_at(branch: impl Into<String>) -> Self {
        Self::RepositoryCopy {
            repository: None,
            branch: Some(branch.into()),
        }
    }

    /// A copy of `repository`, one of the session's Projet, starting from
    /// `branch`, its default one when `None`.
    pub fn copy_of(repository: impl Into<String>, branch: Option<String>) -> Self {
        Self::RepositoryCopy {
            repository: Some(repository.into()),
            branch,
        }
    }
}

/// The Session hébergée an extension asks its Host to open
/// ([`Host::open_session`](crate::Host::open_session)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct OpenSession {
    /// The extension's own name for the session, unique among its sessions:
    /// what it reads, terminates and lists it by.
    pub key: String,
    pub kind: HostedKind,
    #[serde(default)]
    pub config: HostedConfig,
    #[serde(default)]
    pub folder: HostedFolder,
    /// The Projet the session is in: its Operations are in it, and so is the
    /// Contribution au lancement. `None`: in none.
    #[serde(default)]
    pub project: Option<String>,
    /// Its Garde de pilotage: an Operation of the extension the
    /// core asks, as it is written, in addition to its own, before any
    /// gesture that drives its terminal (open it, pop it out, take control
    /// of it, type into it, change its configuration, relaunch it) and
    /// before terminating it. A person it refuses gets nothing of the
    /// terminal, not even a read-only view, and does not end the session.
    /// `None`: the core's Operations alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pilot_guard: Option<Operation>,
}

impl OpenSession {
    /// An agent session `key`, on the instance's defaults, in no Projet; in the
    /// home folder unless another is chosen, or a Projet gives its own
    /// ([`HostedFolder::Unset`]).
    pub fn agent(key: impl Into<String>) -> Self {
        Self::of(key, HostedKind::Agent)
    }

    /// A shell `key`, in no Projet: refused since contract
    /// 1.13, a session is the work of an agent.
    pub fn shell(key: impl Into<String>) -> Self {
        Self::of(key, HostedKind::Shell)
    }

    fn of(key: impl Into<String>, kind: HostedKind) -> Self {
        Self {
            key: key.into(),
            kind,
            config: HostedConfig::default(),
            folder: HostedFolder::default(),
            project: None,
            pilot_guard: None,
        }
    }

    /// The same session, its terminal driven only by whom `guard` allows
    /// ([`OpenSession::pilot_guard`]). The extension fills its resource, verb,
    /// target and Projets; the core never rewrites them.
    pub fn guarded_by(mut self, guard: Operation) -> Self {
        self.pilot_guard = Some(guard);
        self
    }

    /// The same session, launched with `config`.
    pub fn with_config(mut self, config: HostedConfig) -> Self {
        self.config = config;
        self
    }

    /// The same session, working in `folder`.
    pub fn in_folder(mut self, folder: HostedFolder) -> Self {
        self.folder = folder;
        self
    }

    /// The same session, in the Projet `project`.
    pub fn in_project(mut self, project: impl Into<String>) -> Self {
        self.project = Some(project.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_names_its_repository_and_branch_only_when_given() {
        for (folder, json) in [
            (
                HostedFolder::copy_at("develop"),
                serde_json::json!({"kind": "repository_copy", "branch": "develop"}),
            ),
            (
                HostedFolder::copy_of("/r", None),
                serde_json::json!({"kind": "repository_copy", "repository": "/r"}),
            ),
            (HostedFolder::Empty, serde_json::json!({"kind": "empty"})),
            (
                HostedFolder::default(),
                serde_json::json!({"kind": "unset"}),
            ),
        ] {
            assert_eq!(serde_json::to_value(&folder).unwrap(), json);
            assert_eq!(
                serde_json::from_value::<HostedFolder>(json).unwrap(),
                folder
            );
        }
    }
}
