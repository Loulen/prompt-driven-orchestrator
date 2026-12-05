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
//! Over the daemon -> extension direction, the paths below [`CONTROL_PREFIX`]
//! are the channel's own; every other path is the extension's route, relayed
//! by the daemon without the `/ext/<id>` prefix (as a nested router sees it).

use serde::{Deserialize, Serialize};

use crate::{CliSpec, ExtensionSkill, Manifest, UiContributions};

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
        };
        let wire = serde_json::to_value(&handshake).unwrap();
        assert_eq!(wire["manifest"]["id"], json!("demo"));
        assert_eq!(
            serde_json::from_value::<Handshake>(wire).unwrap(),
            handshake
        );
    }
}
