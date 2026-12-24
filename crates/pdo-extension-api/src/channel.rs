//! The Canal d'extension: what an installed extension and the daemon that
//! runs it agree on (ADR draft « une extension installée tourne dans son
//! propre process »).
//!
//! The channel is HTTP and JSON. The daemon creates it and hands it to the
//! process it starts; the extension listens on no TCP port:
//!
//! - **daemon -> extension.** The daemon binds a Unix socket in a folder only
//!   its user reads, and starts the extension with that *listening* socket
//!   inherited as file descriptor [`LISTEN_FD`] (the convention of systemd's
//!   socket activation, without the environment variables). Every request
//!   carries the extension's secret in [`SECRET_HEADER`]; one without it is
//!   refused. The extension first answers the [`Handshake`] and does nothing
//!   else: the daemon checks what it declared (a valid id nobody uses, a
//!   compatible API), and only then tells it to start ([`START_PATH`]) with
//!   its data folder, so a refused executable never touches the data of
//!   another extension.
//! - **extension -> daemon.** The daemon binds a second Unix socket for that
//!   extension and gives its path in [`ENV_HOST_SOCKET`]. The extension's
//!   requests carry the same secret; the daemon names the caller by the
//!   secret, never by something the caller states.
//! - **the process** receives its secret in [`ENV_SECRET`]. Its standard input is a pipe the daemon holds: the
//!   extension exits when it reads the end of that pipe, so it never outlives
//!   a daemon that died.
//!
//! - **the hooks** ([`Hook`]) are `POST`s of a JSON request to [`HOOK_PREFIX`]
//!   `<name>`, answered with JSON, only for the hooks the extension declared in
//!   its [`Handshake`]. A process that is down or silent gives the daemon no
//!   answer, and the daemon takes the hook's neutral answer.
//!
//! Over the daemon -> extension direction, the paths below [`CONTROL_PREFIX`]
//! are the channel's own; every other path is the extension's route, relayed
//! by the daemon without the `/ext/<id>` prefix (as a nested router sees it).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    Actor, ActorDisplay, BugReport, CliSpec, EntityRef, ExtensionSkill, Manifest, Operation,
    RequestParts, ResourceKind, UiContributions,
};

pub mod host;

/// The descriptor the extension finds its listening socket on.
pub const LISTEN_FD: i32 = 3;

/// The environment variable holding the extension's secret.
pub const ENV_SECRET: &str = "PDO_EXTENSION_SECRET";
/// The environment variable holding the path of the daemon's socket for this
/// extension (extension -> daemon).
pub const ENV_HOST_SOCKET: &str = "PDO_EXTENSION_HOST_SOCKET";

/// The header carrying the secret, in both directions.
pub const SECRET_HEADER: &str = "x-pdo-extension-secret";
/// The header carrying the [`Actor`](crate::Actor) the daemon resolved for a
/// relayed request, as JSON. The daemon removes any such header the caller
/// sent.
pub const ACTOR_HEADER: &str = "x-pdo-actor";
/// The header carrying the request's URI as the daemon received it
/// (`/ext/<id>/…?query`), what `OriginalUri` reads in a compiled extension.
pub const ORIGINAL_URI_HEADER: &str = "x-pdo-original-uri";
/// The header the extension's fallback answers with when none of its routes
/// matches: the daemon then answers the `not_found` of a compiled extension.
pub const NO_ROUTE_HEADER: &str = "x-pdo-no-route";

/// The paths the channel reserves in the daemon -> extension direction.
pub const CONTROL_PREFIX: &str = "/_pdo";
/// `GET`: the extension's [`Handshake`].
pub const HANDSHAKE_PATH: &str = "/_pdo/handshake";
/// `POST` a [`StartRequest`]: the extension runs its `start` once, with that
/// data folder. Asked once, after the handshake was accepted.
pub const START_PATH: &str = "/_pdo/start";
/// The paths of the hooks, in the daemon -> extension direction: `POST
/// /_pdo/hook/<name>` with the hook's request as JSON, answered with the hook's
/// answer as JSON ([`Hook::path`]). A request the extension did not declare
/// ([`Handshake::hooks`]) is never sent.
pub const HOOK_PREFIX: &str = "/_pdo/hook/";
/// `GET`, in the extension -> daemon direction: who the secret names
/// ([`WhoAmI`]).
pub const WHOAMI_PATH: &str = "/whoami";

/// `POST` a [`CliRequest`], answered with a [`CliReply`]: one
/// `pdo ext <id> …` call.
pub const CLI_PATH: &str = "/_pdo/cli";
/// `POST` an [`ExtensionCall`](crate::ExtensionCall), answered with a
/// [`CallReply`]: one Appel entre Extensions this extension is the callee of.
pub const CALL_PATH: &str = "/_pdo/call";

/// The version of the channel itself. Raised on an incompatible change.
pub const CHANNEL_VERSION: u32 = 1;

/// What the extension answers when the daemon asks who it is, once the process
/// listens. The daemon only knows an executable until then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handshake {
    /// [`CHANNEL_VERSION`] the extension speaks.
    pub channel: u32,
    pub manifest: Manifest,
    /// What the extension adds to the interface: its contributions as
    /// [`UiContributions::catalogue`] reads them (the 0.1 slots already mapped).
    pub ui: Option<UiContributions>,
    pub cli: Option<CliSpec>,
    /// Whether it serves routes under `/ext/<id>/`.
    pub routes: bool,
    /// The skills it brings, as [`Extension::skills`](crate::Extension::skills)
    /// lists them (they cannot depend on `start`, so they travel here).
    #[serde(default)]
    pub skills: Vec<ExtensionSkill>,
    /// The hooks the extension implements: the daemon sends it those and no
    /// other. `None` (an extension that declares nothing, or a kit older than
    /// the hooks): every hook is sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hooks: Option<Vec<Hook>>,
    /// The Version de contrat the extension is built against
    /// ([`CONTRACT_VERSION`](crate::CONTRACT_VERSION) of the kit that built
    /// it). `None`: built before the number existed, which the daemon reads
    /// as an extension too old.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract: Option<crate::ContractVersion>,
}

/// A hook of the [`Extension`](crate::Extension) trait that crosses the channel.
/// `runner_provider`, `runner_transport` and `runner_private_dirs` never do: an
/// installed extension cannot provide a Runner. `start`, `manifest`, `routes`, `ui`, `cli` and
/// `skills` are not hooks: the handshake and the relay carry them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hook {
    Identify,
    Admit,
    DisplayName,
    Authorize,
    /// `on_create` and `on_create_with_data`: the kit calls the latter.
    OnCreate,
    ValidateCreate,
    OnEvent,
    NodeEnv,
    NodePreamble,
    SessionEnv,
    SessionPreamble,
    TriggerSuspension,
    GitEnv,
    BugReportDestinations,
    ReceiveBugReport,
    GuardEnded,
}

impl Hook {
    /// Every hook of the channel.
    pub const ALL: [Hook; 16] = [
        Hook::Identify,
        Hook::Admit,
        Hook::DisplayName,
        Hook::Authorize,
        Hook::OnCreate,
        Hook::ValidateCreate,
        Hook::OnEvent,
        Hook::NodeEnv,
        Hook::NodePreamble,
        Hook::SessionEnv,
        Hook::SessionPreamble,
        Hook::TriggerSuspension,
        Hook::GitEnv,
        Hook::BugReportDestinations,
        Hook::ReceiveBugReport,
        Hook::GuardEnded,
    ];

    /// The hook's name on the wire (`authorize`, `on_event`…).
    pub fn name(self) -> &'static str {
        match self {
            Hook::Identify => "identify",
            Hook::Admit => "admit",
            Hook::DisplayName => "display_name",
            Hook::Authorize => "authorize",
            Hook::OnCreate => "on_create",
            Hook::ValidateCreate => "validate_create",
            Hook::OnEvent => "on_event",
            Hook::NodeEnv => "node_env",
            Hook::NodePreamble => "node_preamble",
            Hook::SessionEnv => "session_env",
            Hook::SessionPreamble => "session_preamble",
            Hook::TriggerSuspension => "trigger_suspension",
            Hook::GitEnv => "git_env",
            Hook::BugReportDestinations => "bug_report_destinations",
            Hook::ReceiveBugReport => "receive_bug_report",
            Hook::GuardEnded => "guard_ended",
        }
    }

    /// The path the daemon posts the hook's request to.
    pub fn path(self) -> String {
        format!("{HOOK_PREFIX}{}", self.name())
    }

    /// The hook whose path is `path`, if it is one.
    pub fn from_path(path: &str) -> Option<Hook> {
        let name = path.strip_prefix(HOOK_PREFIX)?;
        Hook::ALL.into_iter().find(|hook| hook.name() == name)
    }
}

/// The hooks an extension declares ([`Extension::hooks`](crate::Extension::hooks)).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct HookSet(BTreeSet<Hook>);

impl HookSet {
    pub fn of(hooks: impl IntoIterator<Item = Hook>) -> Self {
        Self(hooks.into_iter().collect())
    }

    pub fn contains(&self, hook: Hook) -> bool {
        self.0.contains(&hook)
    }

    pub fn to_vec(&self) -> Vec<Hook> {
        self.0.iter().copied().collect()
    }
}

/// The head of the request `identify` and `admit` are asked about: method,
/// URI, headers (never the body). A header whose value is not text is left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestHead {
    pub method: String,
    pub uri: String,
    pub headers: Vec<(String, String)>,
}

impl RequestHead {
    pub fn of(parts: &RequestParts) -> Self {
        Self {
            method: parts.method.to_string(),
            uri: parts.uri.to_string(),
            headers: parts
                .headers
                .iter()
                .filter_map(|(name, value)| {
                    Some((name.to_string(), value.to_str().ok()?.to_string()))
                })
                .collect(),
        }
    }

    /// The request parts the head describes, `None` when it describes none
    /// (an invalid method, URI or header).
    pub fn parts(&self) -> Option<RequestParts> {
        let mut request = axum::http::Request::builder()
            .method(self.method.as_str())
            .uri(self.uri.as_str());
        for (name, value) in &self.headers {
            request = request.header(name.as_str(), value.as_str());
        }
        Some(request.body(()).ok()?.into_parts().0)
    }
}

/// `display_name` and `bug_report_destinations`: the Actor asked about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActorRequest {
    pub actor: Actor,
}

/// `display_name`'s answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayAnswer {
    pub display: Option<ActorDisplay>,
}

/// `authorize`: who asks to do what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizeRequest {
    pub actor: Actor,
    pub operation: Operation,
}

/// `on_create`: the entity just created, and the value its creation carried
/// for this extension, if any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateRequest {
    pub actor: Actor,
    pub entity: EntityRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

/// `validate_create`: the value a creation carries for this extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidateRequest {
    pub actor: Actor,
    pub kind: ResourceKind,
    pub value: serde_json::Value,
}

/// `validate_create`'s answer: the reason it refuses, `None` when it accepts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidateAnswer {
    pub refused: Option<String>,
}

/// `on_event`: the event, as `/ws` broadcasts it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventRequest {
    pub event: serde_json::Value,
}

/// `node_preamble`, `session_preamble`, `trigger_suspension`: a text, or none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextAnswer {
    pub text: Option<String>,
}

/// `receive_bug_report`: the Actor who sends, and the report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BugReportRequest {
    pub actor: Actor,
    pub report: BugReport,
}

/// What the daemon asks on [`START_PATH`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartRequest {
    /// The extension's own data folder, `~/.pdo/extensions/<id>/`, created.
    pub data_dir: String,
}

/// What the daemon asks on [`CLI_PATH`]: a [`CliInvocation`](crate::CliInvocation)
/// in JSON, its standard input in base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliRequest {
    pub args: Vec<String>,
    /// Base64 of what the command read on its standard input.
    pub stdin: String,
    pub actor: crate::Actor,
    pub cwd: Option<String>,
}

/// What the extension answers on [`CLI_PATH`]: the bytes `pdo ext` writes
/// (base64) and its exit code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliReply {
    pub code: u8,
    pub stdout: String,
    pub stderr: String,
}

/// What the extension answers on [`CALL_PATH`].
pub type CallReply = Result<serde_json::Value, crate::CallRefused>;

/// What the daemon answers on [`WHOAMI_PATH`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhoAmI {
    pub id: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_handshake_reads_back_what_it_wrote() {
        let handshake = Handshake {
            channel: CHANNEL_VERSION,
            manifest: Manifest::new("demo", "Demo", "1.0.0"),
            ui: Some(UiContributions::bundle("/ext/demo/ui.js", 19)),
            cli: Some(CliSpec::new("A demo")),
            routes: true,
            skills: Vec::new(),
            hooks: None,
            contract: Some(crate::CONTRACT_VERSION),
        };
        let wire = serde_json::to_value(&handshake).unwrap();
        assert_eq!(wire["manifest"]["id"], json!("demo"));
        assert_eq!(
            serde_json::from_value::<Handshake>(wire).unwrap(),
            handshake
        );
    }
}
