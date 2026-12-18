//! The Sessions hébergées (API 0.19, ADR-0092 of the core): a session of an
//! agent, or a shell, an extension has the core hold outside any Run, through
//! its [`Host`](crate::Host). The core records it, keeps it alive across a
//! restart of the daemon, publishes each change of its state and never writes
//! into its folder.

use std::fmt;
use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};

use crate::{Actor, Denied, Operation};

/// What a Session hébergée runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum HostedKind {
    /// An agent, on a harness: the Contribution au lancement of the
    /// extensions, then its initial prompt, and nothing of the core.
    Agent,
    /// An interactive shell.
    Shell,
}

/// How an agent session is launched. Every field left empty takes the
/// instance's default (the default harness, its default model and effort, no
/// initial prompt). A shell reads none of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HostedConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// What the agent reads after the extensions' text, if anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
}

impl HostedConfig {
    /// The same configuration, on the harness `harness`.
    pub fn on_harness(mut self, harness: impl Into<String>) -> Self {
        self.harness = Some(harness.into());
        self
    }

    /// The same configuration, with the model `model`.
    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// The same configuration, at the effort `effort`.
    pub fn with_effort(mut self, effort: impl Into<String>) -> Self {
        self.effort = Some(effort.into());
        self
    }

    /// The same configuration, with the initial prompt `prompt`.
    pub fn with_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.prompt = Some(prompt.into());
        self
    }
}

/// Where a Session hébergée works. The core never writes there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum HostedFolder {
    /// An absolute path to an existing folder.
    Path { path: String },
    /// The primary repository of the session's Projet.
    ProjectRepo,
    /// The home folder of the daemon's user.
    #[default]
    Home,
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
    /// An agent session `key`, on the instance's defaults, in the home folder,
    /// in no Projet.
    pub fn agent(key: impl Into<String>) -> Self {
        Self::of(key, HostedKind::Agent)
    }

    /// A shell `key`, in the home folder, in no Projet.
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

/// Where a Session hébergée stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum HostedState {
    /// Recorded, its process being launched.
    Starting,
    Running,
    /// Its agent declared it waits for a person (`pdo wait-user`).
    AwaitingUser,
    /// Over: see its [`EndReason`].
    Ended,
}

impl HostedState {
    /// Whether it holds a process (and a slot of the Cap).
    pub fn is_live(self) -> bool {
        !matches!(self, HostedState::Ended)
    }
}

/// Why a Session hébergée ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum EndReason {
    /// Someone terminated it.
    Terminated,
    /// Its process exited, or was gone when the daemon started.
    Exited,
}

/// The Zoom du terminal of a session nobody changed, in percent.
pub const DEFAULT_TERMINAL_ZOOM: u16 = 100;
/// The smallest Zoom du terminal, in percent.
pub const MIN_TERMINAL_ZOOM: u16 = 50;
/// The largest Zoom du terminal, in percent.
pub const MAX_TERMINAL_ZOOM: u16 = 200;

fn default_terminal_zoom() -> u16 {
    DEFAULT_TERMINAL_ZOOM
}

/// A Session hébergée, as the core records it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HostedSession {
    /// The session's name: what its terminal is opened by
    /// (`/sessions/<id>/pty`).
    pub id: String,
    /// The extension that opened it.
    pub extension: String,
    pub key: String,
    pub kind: HostedKind,
    pub config: HostedConfig,
    /// The folder as it was asked for.
    pub folder: HostedFolder,
    /// The folder it works in, resolved when it was opened.
    pub cwd: String,
    pub project: Option<String>,
    /// The Actor who started it; `None` when the core does not know it.
    pub started_by: Option<Actor>,
    pub state: HostedState,
    /// Set once it ended.
    pub end_reason: Option<EndReason>,
    /// What its agent said it waits for (`pdo wait-user --message`), while it
    /// is `awaiting_user`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_message: Option<String>,
    /// Its Zoom du terminal: the size of its terminal's text, in percent
    /// ([`MIN_TERMINAL_ZOOM`] to [`MAX_TERMINAL_ZOOM`]), the same on every
    /// Poste ([`Host::zoom_session`](crate::Host::zoom_session)).
    #[serde(default = "default_terminal_zoom")]
    pub terminal_zoom: u16,
    /// Its Garde de pilotage, as the extension opened it with
    /// ([`OpenSession::pilot_guard`]); `None` for a session without one, or
    /// recorded before the core knew it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pilot_guard: Option<Operation>,
    /// When it was opened, then last changed (RFC 3339).
    pub created_at: String,
    pub updated_at: String,
}

impl HostedSession {
    /// The session `id` an extension opened under `key`, working in `cwd`,
    /// just recorded: starting, on the defaults, in the home folder, in no
    /// Projet, started by nobody known.
    pub fn new(
        id: impl Into<String>,
        extension: impl Into<String>,
        key: impl Into<String>,
        kind: HostedKind,
        cwd: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            extension: extension.into(),
            key: key.into(),
            kind,
            config: HostedConfig::default(),
            folder: HostedFolder::default(),
            cwd: cwd.into(),
            project: None,
            started_by: None,
            state: HostedState::Starting,
            end_reason: None,
            wait_message: None,
            terminal_zoom: DEFAULT_TERMINAL_ZOOM,
            pilot_guard: None,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }
}

/// Why the core did not do what an extension asked of a Session hébergée: an
/// HTTP status and a message, as a route of the extension would answer them.
/// A refused Operation also carries its [`Denied`] (CORE-208): the extension
/// answers it with `denied.into_response()`, the body of a refusal of the
/// core, so the person reads the Phrase de refus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HostedRefusal {
    pub status: u16,
    pub message: String,
    /// The refusal of the Operation, when the authorization refused it.
    pub denied: Option<Denied>,
}

impl HostedRefusal {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
            denied: None,
        }
    }

    /// `403`: the authorization refused the Operation. The message is the
    /// refusal's technical one; the [`Denied`] travels with it.
    pub fn refused(denied: Denied) -> Self {
        Self {
            status: 403,
            message: denied.to_string(),
            denied: Some(denied),
        }
    }

    /// `503`: this host holds no Session hébergée.
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(503, message)
    }
}

impl fmt::Display for HostedRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.status)
    }
}

impl std::error::Error for HostedRefusal {}

impl From<Denied> for HostedRefusal {
    fn from(denied: Denied) -> Self {
        Self::refused(denied)
    }
}

/// What a gesture on a Session hébergée answers: the session as it now
/// stands, or the refusal.
pub type HostedGesture =
    Pin<Box<dyn Future<Output = Result<HostedSession, HostedRefusal>> + Send + 'static>>;

/// Why a host that holds no Session hébergée refuses a gesture on one.
pub(crate) const NO_HOSTED_SESSION: &str = "this host holds no hosted session";

/// The answer of a gesture on a Session hébergée of a host that holds none:
/// the default of [`Host::open_session`](crate::Host::open_session) and its
/// siblings.
pub(crate) fn no_hosted_session() -> HostedGesture {
    Box::pin(std::future::ready(Err(HostedRefusal::unavailable(
        NO_HOSTED_SESSION,
    ))))
}

/// One Artefact live of a Session hébergée: a file its agent wrote in its
/// `PDO_LIVE_DIR`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LiveArtifact {
    /// Its path under `PDO_LIVE_DIR`, `/`-separated (`notes/plan.md`).
    pub path: String,
    /// Its size, in bytes.
    pub size: u64,
    /// When it was last written (RFC 3339).
    pub modified_at: String,
}

impl LiveArtifact {
    pub fn new(path: impl Into<String>, size: u64, modified_at: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            size,
            modified_at: modified_at.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> HostedSession {
        HostedSession {
            id: "pdo-hosted-1a2b3c4d5e6f".into(),
            extension: "test".into(),
            key: "k1".into(),
            kind: HostedKind::Agent,
            config: HostedConfig::default().with_model("opus"),
            folder: HostedFolder::Path {
                path: "/tmp/x".into(),
            },
            cwd: "/tmp/x".into(),
            project: Some("p1".into()),
            started_by: Some(Actor::LocalOperator),
            state: HostedState::Ended,
            end_reason: Some(EndReason::Terminated),
            wait_message: None,
            terminal_zoom: 150,
            pilot_guard: None,
            created_at: "2026-10-28T10:00:00Z".into(),
            updated_at: "2026-10-28T10:05:00Z".into(),
        }
    }

    #[test]
    fn a_wait_message_travels_only_when_there_is_one() {
        let mut waiting = session();
        assert!(serde_json::to_value(&waiting)
            .unwrap()
            .get("wait_message")
            .is_none());
        waiting.state = HostedState::AwaitingUser;
        waiting.wait_message = Some("Which DB?".into());
        let json = serde_json::to_value(&waiting).unwrap();
        assert_eq!(json["state"], "awaiting_user");
        assert_eq!(json["wait_message"], "Which DB?");
        assert_eq!(
            serde_json::from_value::<HostedSession>(json).unwrap(),
            waiting
        );
    }

    #[test]
    fn a_session_carries_its_zoom_and_one_recorded_without_it_is_at_100() {
        let json = serde_json::to_value(session()).unwrap();
        assert_eq!(json["terminal_zoom"], 150);
        let mut legacy = json;
        legacy.as_object_mut().unwrap().remove("terminal_zoom");
        let read: HostedSession = serde_json::from_value(legacy).unwrap();
        assert_eq!(read.terminal_zoom, DEFAULT_TERMINAL_ZOOM);
        assert_eq!(
            HostedSession::new("i", "e", "k", HostedKind::Shell, "/").terminal_zoom,
            100
        );
    }

    #[test]
    fn an_open_defaults_to_the_home_folder_in_no_projet() {
        let open = OpenSession::shell("s");
        assert_eq!(open.folder, HostedFolder::Home);
        assert_eq!(open.project, None);
        assert_eq!(open.config, HostedConfig::default());
        let open: OpenSession =
            serde_json::from_value(serde_json::json!({ "key": "a", "kind": "agent" })).unwrap();
        assert_eq!(open, OpenSession::agent("a"));
        let open = OpenSession::agent("b")
            .in_project("p1")
            .in_folder(HostedFolder::ProjectRepo)
            .with_config(HostedConfig::default().with_prompt("hi"));
        assert_eq!(
            serde_json::to_value(&open).unwrap(),
            serde_json::json!({
                "key": "b", "kind": "agent", "config": { "prompt": "hi" },
                "folder": { "kind": "project_repo" }, "project": "p1",
            })
        );
    }

    #[test]
    fn an_open_without_a_pilot_guard_carries_none_and_reads_back_without_one() {
        let json = serde_json::to_value(OpenSession::shell("s")).unwrap();
        assert!(json.get("pilot_guard").is_none());
        let open: OpenSession = serde_json::from_value(json).unwrap();
        assert_eq!(open.pilot_guard, None);
        let legacy = serde_json::to_value(session()).unwrap();
        assert!(legacy.get("pilot_guard").is_none());
        assert_eq!(
            serde_json::from_value::<HostedSession>(legacy)
                .unwrap()
                .pilot_guard,
            None
        );
    }

    #[test]
    fn a_pilot_guard_travels_as_an_operation_on_the_wire() {
        let guard = Operation::new(
            crate::ResourceKind::Extension {
                extension: "test".into(),
                kind: "note".into(),
            },
            crate::Verb::Action("pilot".into()),
        )
        .in_projects(["p1"]);
        let open = OpenSession::shell("g1")
            .in_project("p1")
            .guarded_by(guard.clone());
        let json = serde_json::to_value(&open).unwrap();
        assert_eq!(
            json["pilot_guard"],
            serde_json::json!({
                "resource": "test/note",
                "verb": { "action": "pilot" },
                "target": null,
                "projects": ["p1"],
            })
        );
        let read: OpenSession = serde_json::from_value(json).unwrap();
        assert_eq!(read.pilot_guard, Some(guard.clone()));
        let mut recorded = session();
        recorded.pilot_guard = Some(guard);
        assert_eq!(
            serde_json::from_value::<HostedSession>(serde_json::to_value(&recorded).unwrap())
                .unwrap(),
            recorded
        );
    }

    #[test]
    fn only_an_ended_session_holds_no_process() {
        assert!(HostedState::Starting.is_live());
        assert!(HostedState::Running.is_live());
        assert!(HostedState::AwaitingUser.is_live());
        assert!(!HostedState::Ended.is_live());
        assert_eq!(
            HostedRefusal::new(409, "session cap reached").to_string(),
            "session cap reached (409)"
        );
    }

    #[test]
    fn a_refused_operation_carries_its_denied_and_reads_as_before() {
        let refusal = HostedRefusal::refused(Denied::new("r").saying("P"));
        assert_eq!(refusal.status, 403);
        assert_eq!(refusal.message, "operation refused: r");
        assert_eq!(refusal.to_string(), "operation refused: r (403)");
        let denied = refusal.denied.expect("the denied travels");
        assert_eq!(denied.sentence(), "P");
        assert_eq!(denied.reason, "r");
    }

    #[test]
    fn a_denied_without_a_sentence_becomes_a_refusal_with_the_generic_one() {
        let refusal = HostedRefusal::from(Denied::new("r"));
        assert_eq!(refusal, HostedRefusal::refused(Denied::new("r")));
        assert_eq!(
            refusal.denied.as_ref().map(Denied::sentence),
            Some(crate::GENERIC_REFUSAL)
        );
    }

    #[test]
    fn a_refusal_other_than_an_operation_carries_no_denied() {
        assert_eq!(HostedRefusal::new(409, "x").denied, None);
        assert_eq!(HostedRefusal::unavailable("y").denied, None);
    }
}
