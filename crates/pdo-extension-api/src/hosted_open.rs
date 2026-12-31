//! What an extension opens a Session hébergée with: its key, its agent, where
//! it works, its Projet and its Garde de pilotage.

use serde::{Deserialize, Serialize};

use crate::run_creation::{is_deep_link, label_refusal};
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

/// What opened a Session hébergée, as a person reads it (contract 1.16): the
/// `kind` of thing it was opened from, which one by its `name`, and its `link`.
/// The core refuses (`400`) a blank `kind` or `name`, one longer than
/// [`Provenance::MAX_LABEL`](crate::Provenance::MAX_LABEL) characters, and a
/// link that is not a deep link of the interface.
///
/// The core shows them to whoever may read the session: they hold nothing that
/// person should not read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SessionOrigin {
    /// What it was opened from, the same word for all of them: the Stats add
    /// up the sessions by it.
    pub kind: String,
    /// Which one; `None` when there is only one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Where it is, as a deep link of the interface (`#/ext/…`, `#/runs/…`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

impl SessionOrigin {
    pub fn new(kind: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            name: None,
            link: None,
        }
    }

    /// The same origin, the one named `name`.
    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The same origin, opened at `link`.
    pub fn at(mut self, link: impl Into<String>) -> Self {
        self.link = Some(link.into());
        self
    }

    /// Why the core refuses this origin, if it does.
    pub fn refusal(&self) -> Option<String> {
        let (name, link) = (self.name.as_deref(), self.link.as_deref());
        label_refusal("the kind of a session's origin", &self.kind)
            .or_else(|| label_refusal("the name of a session's origin", name?))
            .or_else(|| {
                let link = link.filter(|link| !is_deep_link(link))?;
                Some(format!(
                    "the link of a session's origin must be a deep link of the interface \
                     (`#/ext/…` or `#/runs/…`): `{link}`"
                ))
            })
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
    /// How people name the session (contract 1.16): the name of the Run that
    /// executes it. `None`: the extension's id and the `key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What opened the session, as people read it (contract 1.16): the Runs
    /// list and the page of its Run show it in place of a Pipeline, and the
    /// Stats add up its cost by it. `None`: the extension alone, by its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<SessionOrigin>,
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
            title: None,
            origin: None,
        }
    }

    /// The same session, named `title` to people.
    pub fn titled(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The same session, opened from `origin`.
    pub fn opened_from(mut self, origin: SessionOrigin) -> Self {
        self.origin = Some(origin);
        self
    }

    /// Why the core refuses to open it as people would read it, if it does: a
    /// blank or too long [`title`](Self::title), or what
    /// [`SessionOrigin::refusal`] says.
    pub fn display_refusal(&self) -> Option<String> {
        let title = self.title.as_deref();
        title
            .and_then(|title| label_refusal("the title of a session", title))
            .or_else(|| self.origin.as_ref()?.refusal())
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
    fn a_session_says_what_opened_it_and_reads_without_it() {
        let origin = SessionOrigin::new("Board")
            .named("Sprint")
            .at("#/ext/test/1");
        let open = OpenSession::agent("k").titled("Plan").opened_from(origin);
        assert_eq!(open.display_refusal(), None);
        let json = serde_json::to_value(&open).unwrap();
        assert_eq!(json["title"], "Plan");
        assert_eq!(
            json["origin"],
            serde_json::json!({"kind": "Board", "name": "Sprint", "link": "#/ext/test/1"})
        );
        assert_eq!(serde_json::from_value::<OpenSession>(json).unwrap(), open);

        let bare = OpenSession::agent("k");
        assert_eq!(bare.display_refusal(), None);
        let json = serde_json::to_value(&bare).unwrap();
        assert!(json.get("title").is_none() && json.get("origin").is_none());
        assert_eq!(serde_json::from_value::<OpenSession>(json).unwrap(), bare);
    }

    #[test]
    fn a_title_or_an_origin_nobody_can_read_is_refused() {
        let long = "x".repeat(crate::Provenance::MAX_LABEL + 1);
        let from = |origin| OpenSession::agent("k").opened_from(origin);
        for open in [
            OpenSession::agent("k").titled("  "),
            OpenSession::agent("k").titled(&long),
            from(SessionOrigin::new("")),
            from(SessionOrigin::new("Board").named(" ")),
            from(SessionOrigin::new("Board").named("a\nb")),
            from(SessionOrigin::new("Board").at("https://example.com")),
            from(SessionOrigin::new("Board").at("javascript:alert(1)")),
        ] {
            assert!(open.display_refusal().is_some(), "{open:?}");
        }
    }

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
