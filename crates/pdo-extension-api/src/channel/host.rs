//! The extension -> daemon direction of the Canal d'extension: every method
//! of the [`Host`](crate::Host) as one JSON call (CORE-455).
//!
//! The extension `POST`s a [`HostCall`] to [`HOST_CALL_PATH`] on the host
//! socket, with its secret; the daemon names the caller by that secret, runs
//! the method on the Host of that extension, and answers the method's result
//! as JSON, in the shape [`HostCall`]'s variants document. The answer's body
//! is `serde_json` of the Rust result, so `Result` is `{"Ok": …}` /
//! `{"Err": …}`.
//!
//! The wire carries no « who calls »: a field naming the caller does not
//! exist, so an extension cannot act under another's id. Methods that are not
//! here (`runner_lost`, `runner_place_freed`, `runner_capacity_changed`)
//! belong to the Runners, which an installed extension does not provide.

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    Actor, EntityRef, ExtensionEvent, HarnessesQuery, HostedConfig, NewRun, NodeWrite, OpenSession,
    Operation, OperationApplied, RunPeriod, SandboxFloor,
};

/// `POST`, in the extension -> daemon direction: a [`HostCall`].
pub const HOST_CALL_PATH: &str = "/host/call";

/// One call to the Host. The answer of each variant, as the trait's method
/// returns it (serialized), is in its documentation; a method that returns a
/// future answers what the future resolves to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "args", rename_all = "snake_case")]
pub enum HostCall {
    /// -> [`AuthorizationWire`].
    Authorize { actor: Actor, operation: Operation },
    /// -> `null`. The `guard` rides beside the event, which never carries it.
    Publish {
        event: ExtensionEvent,
        guard: Option<Operation>,
    },
    /// -> `null`.
    Applied { applied: OperationApplied },
    /// -> [`Attributes`](crate::Attributes).
    OnCreate { actor: Actor, entity: EntityRef },
    /// -> `Option<ActorDisplay>`.
    DisplayName { actor: Actor },
    /// -> `Vec<Resource>`.
    Catalogue,
    /// -> `Result<String, RunNotCreated>`.
    CreateRun { actor: Actor, run: NewRun },
    /// -> `Option<String>`.
    ProjectName { project_id: String },
    /// -> `Option<String>`.
    RunProject { run_id: String },
    /// -> `null`.
    TriggersChanged,
    /// -> `null`.
    ImposeSandbox { floor: Option<SandboxFloor> },
    /// -> `Vec<Presence>`.
    Presences { run_id: String },
    /// -> `Option<RunCost>`.
    RunCost { run_id: String },
    /// -> `Option<RunMergeState>`.
    RunMergeState { run_id: String },
    /// -> `Option<RunNames>`.
    RunNames { run_id: String },
    /// -> `Result<Vec<HistoricRun>, HistoryUnread>`.
    Runs { actor: Actor, period: RunPeriod },
    /// -> `Result<Vec<RunEvent>, HistoryUnread>`.
    RunEvents { actor: Actor, run_id: String },
    /// -> `Result<Vec<NodeSteering>, HistoryUnread>`.
    RunSteering { actor: Actor, run_id: String },
    /// -> `Result<PipelineHarnesses, HarnessesUnread>`.
    PipelineHarnesses { actor: Actor, query: HarnessesQuery },
    /// -> `Option<RunWorktree>`.
    RunWorktree { run_id: String },
    /// -> `String`.
    PublicUrl,
    /// -> `Result<HostedSession, HostedRefusal>`.
    OpenSession { actor: Actor, open: OpenSession },
    /// -> `Option<String>` (contract 1.13).
    HostedPathRefused,
    /// -> `Option<HostedSession>`.
    HostedSession { key: String },
    /// -> `Vec<HostedSession>`.
    HostedSessions,
    /// -> `Result<HostedSession, HostedRefusal>`.
    TerminateSession { actor: Actor, key: String },
    /// -> `Result<HostedSession, HostedRefusal>`.
    RelaunchSession { actor: Actor, key: String },
    /// -> `Result<HostedSession, HostedRefusal>` (contract 1.15).
    ResumeSession {
        actor: Actor,
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answer: Option<String>,
    },
    /// -> `Result<HostedSession, HostedRefusal>`.
    ConfigureSession {
        actor: Actor,
        key: String,
        config: HostedConfig,
    },
    /// -> `Result<HostedSession, HostedRefusal>`.
    ZoomSession {
        actor: Actor,
        key: String,
        zoom: u16,
    },
    /// -> `Result<HostedSession, HostedRefusal>`.
    TypeInSession {
        actor: Actor,
        key: String,
        text: String,
    },
    /// -> `Result<HostedSession, HostedRefusal>`.
    ForgetSession { actor: Actor, key: String },
    /// -> `Result<Vec<LiveArtifact>, HostedRefusal>`.
    LiveArtifacts { key: String },
    /// -> `Result<String, HostedRefusal>`: the content in base64
    /// ([`encode_bytes`]).
    LiveArtifact { key: String, path: String },
    /// -> `Result<NodeWritten, NodeNotWritten>`.
    WriteToNode { actor: Actor, write: NodeWrite },
    /// -> `Result<Value, CallRefused>` (the Appel entre Extensions).
    CallExtension {
        actor: Actor,
        callee: String,
        name: String,
        payload: Value,
    },
}

/// What [`HostCall::Authorize`] answers: the [`Authorization`](crate::Authorization)
/// whole. Its own JSON form (the one `POST /authorize` answers) always
/// replaces a missing sentence with the generic one, so the channel carries
/// this one instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum AuthorizationWire {
    Allow,
    Deny {
        reason: String,
        sentence: Option<String>,
        concealed: bool,
    },
}

impl From<crate::Authorization> for AuthorizationWire {
    fn from(authorization: crate::Authorization) -> Self {
        match authorization {
            crate::Authorization::Allow => Self::Allow,
            crate::Authorization::Deny {
                reason,
                sentence,
                concealed,
            } => Self::Deny {
                reason,
                sentence,
                concealed,
            },
        }
    }
}

impl From<AuthorizationWire> for crate::Authorization {
    fn from(wire: AuthorizationWire) -> Self {
        match wire {
            AuthorizationWire::Allow => Self::Allow,
            AuthorizationWire::Deny {
                reason,
                sentence,
                concealed,
            } => Self::Deny {
                reason,
                sentence,
                concealed,
            },
        }
    }
}

/// Bytes as the channel carries them.
pub fn encode_bytes(bytes: &[u8]) -> String {
    BASE64.encode(bytes)
}

/// The bytes [`encode_bytes`] wrote, `None` for text that is not base64.
pub fn decode_bytes(text: &str) -> Option<Vec<u8>> {
    BASE64.decode(text.as_bytes()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The frozen form of a call: a rename of a method or of a field breaks
    /// the extensions already built.
    #[test]
    fn a_call_is_the_method_and_its_arguments() {
        let call = HostCall::TypeInSession {
            actor: Actor::LocalOperator,
            key: "k".into(),
            text: "hi".into(),
        };
        assert_eq!(
            serde_json::to_value(&call).unwrap(),
            json!({
                "method": "type_in_session",
                "args": { "actor": { "kind": "local_operator" }, "key": "k", "text": "hi" },
            })
        );
        assert_eq!(
            serde_json::to_value(HostCall::PublicUrl).unwrap(),
            json!({ "method": "public_url" })
        );
        let wire = json!({ "method": "project_name", "args": { "project_id": "p1" } });
        assert_eq!(
            serde_json::from_value::<HostCall>(wire).unwrap(),
            HostCall::ProjectName {
                project_id: "p1".into()
            }
        );
    }

    #[test]
    fn bytes_read_back_what_they_wrote() {
        let bytes = [0u8, 255, 10, 13];
        assert_eq!(decode_bytes(&encode_bytes(&bytes)), Some(bytes.to_vec()));
        assert_eq!(decode_bytes("not base64!"), None);
    }

    #[test]
    fn an_authorization_keeps_its_missing_sentence() {
        use crate::Authorization;
        let silent = Authorization::deny("no");
        let wire = serde_json::to_value(AuthorizationWire::from(silent.clone())).unwrap();
        assert_eq!(
            wire,
            json!({ "decision": "deny", "reason": "no", "sentence": null, "concealed": false })
        );
        let back: Authorization = serde_json::from_value::<AuthorizationWire>(wire)
            .unwrap()
            .into();
        assert_eq!(back, silent);
        assert_eq!(
            serde_json::to_value(AuthorizationWire::Allow).unwrap(),
            json!({ "decision": "allow" })
        );
    }
}
