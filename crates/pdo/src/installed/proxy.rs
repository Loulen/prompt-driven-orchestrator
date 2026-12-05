//! What the daemon registers for an installed extension: an [`Extension`]
//! that answers from its handshake and asks its process for the rest. The
//! core's contexts cannot tell it from a compiled extension.
//!
//! Crossing the channel in this version: `manifest`, `ui`, the routes (by the
//! relay, not here), `cli` / `run_cli`, `skills` and `on_call` (the Appel entre
//! Extensions). Every other hook keeps the trait's neutral default until the
//! ticket that carries them.
//!
//! `run_cli` and `on_call` are synchronous in the trait and the daemon calls
//! them from a blocking thread: they drive the channel with the runtime's
//! `Handle::block_on`.

use std::sync::{Arc, Weak};

use axum::body::Body;
use http_body_util::BodyExt;
use pdo_extension_api::channel::{
    CallReply, CliReply, CliRequest, Handshake, CALL_PATH, CLI_PATH, SECRET_HEADER,
};
use pdo_extension_api::{
    CallRefused, CliInvocation, CliOutput, CliSpec, Extension, ExtensionCall, ExtensionSkill,
    Manifest, UiContributions,
};
use serde::de::DeserializeOwned;
use serde::Serialize;

use super::channel;
use super::supervisor::{ExtensionSupervisor, Lookup};

/// The registered face of an installed extension.
pub struct RemoteExtension {
    manifest: Manifest,
    ui: Option<UiContributions>,
    cli: Option<CliSpec>,
    skills: Vec<ExtensionSkill>,
    process: Process,
}

/// How to reach the process of the extension `id` as it is now: its socket
/// changes when it restarts, so it is looked up at each call.
struct Process {
    id: String,
    supervisor: Weak<ExtensionSupervisor>,
    runtime: tokio::runtime::Handle,
}

impl RemoteExtension {
    /// Must be called from within the daemon's runtime: the synchronous hooks
    /// drive it from their blocking threads.
    pub(super) fn new(handshake: &Handshake, supervisor: &Arc<ExtensionSupervisor>) -> Self {
        Self {
            manifest: handshake.manifest.clone(),
            ui: handshake.ui.clone(),
            cli: handshake.cli.clone(),
            skills: handshake.skills.clone(),
            process: Process {
                id: handshake.manifest.id.clone(),
                supervisor: Arc::downgrade(supervisor),
                runtime: tokio::runtime::Handle::current(),
            },
        }
    }
}

impl Process {
    /// `POST` `body` as JSON to `path` of the process, and read its JSON
    /// answer. Blocking: called from a blocking thread, never from an async
    /// worker.
    fn post<B: Serialize, A: DeserializeOwned>(&self, path: &str, body: &B) -> Result<A, String> {
        let supervisor = self
            .supervisor
            .upgrade()
            .ok_or_else(|| "the daemon is stopping".to_string())?;
        let target = match supervisor.lookup(&self.id) {
            Lookup::Ready(target) => target,
            Lookup::Down(why) => {
                return Err(format!("extension `{}` is unavailable: {why}", self.id))
            }
            Lookup::Absent => return Err(format!("extension `{}` was removed", self.id)),
        };
        let body = serde_json::to_vec(body).map_err(|e| e.to_string())?;
        self.runtime.block_on(async move {
            let request = hyper::Request::builder()
                .method("POST")
                .uri(path)
                .header(SECRET_HEADER, &target.secret)
                .header("content-type", "application/json")
                .body(Body::from(body))
                .map_err(|e| e.to_string())?;
            let response = channel::send(&target.socket, request)
                .await
                .map_err(|e| format!("{e:#}"))?;
            let status = response.status();
            let bytes = response
                .into_body()
                .collect()
                .await
                .map_err(|e| e.to_string())?
                .to_bytes();
            if !status.is_success() {
                return Err(format!("the extension answered {status}"));
            }
            serde_json::from_slice(&bytes)
                .map_err(|e| format!("its answer is not as expected: {e}"))
        })
    }
}

impl Extension for RemoteExtension {
    fn manifest(&self) -> Manifest {
        self.manifest.clone()
    }

    fn ui(&self) -> Option<UiContributions> {
        self.ui.clone()
    }

    fn cli(&self) -> Option<CliSpec> {
        self.cli.clone()
    }

    fn run_cli(&self, invocation: &CliInvocation) -> CliOutput {
        use base64::engine::general_purpose::STANDARD as BASE64;
        use base64::Engine;
        let request = CliRequest {
            args: invocation.args.clone(),
            stdin: BASE64.encode(&invocation.stdin),
            actor: invocation.actor.clone(),
            cwd: invocation.cwd.as_ref().map(|cwd| cwd.display().to_string()),
        };
        let reply: Result<CliReply, String> = self.process.post(CLI_PATH, &request);
        let decoded = reply.and_then(|reply| {
            let bytes = |text: &str| BASE64.decode(text.as_bytes()).map_err(|e| e.to_string());
            let mut output = CliOutput::success(bytes(&reply.stdout)?);
            output.stderr = bytes(&reply.stderr)?;
            output.code = reply.code;
            Ok(output)
        });
        decoded.unwrap_or_else(|why| {
            CliOutput::failure(
                1,
                format!(
                    "extension `{}` cannot run its command line: {why}\n",
                    self.manifest.id
                ),
            )
        })
    }

    fn skills(&self) -> Vec<ExtensionSkill> {
        self.skills.clone()
    }

    fn on_call(&self, call: &ExtensionCall) -> Result<serde_json::Value, CallRefused> {
        let reply: Result<CallReply, String> = self.process.post(CALL_PATH, call);
        match reply {
            Ok(answer) => answer,
            Err(why) => Err(CallRefused::failed(why)),
        }
    }
}
