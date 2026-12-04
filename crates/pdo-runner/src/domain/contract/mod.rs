//! The runner contract: the messages the decision side of a Run and a Runner
//! exchange, and the protocol version they open with.
//!
//! Every message is serde, so a transport other than the in-memory one can
//! carry it unchanged. A field added later is optional and an unknown field is
//! ignored, so a minor change never breaks a peer; a breaking change bumps
//! [`PROTOCOL_VERSION`] and the opening handshake refuses a peer that does not
//! speak it ([`negotiate`]).

mod attempt;
mod codec;
mod command;
mod event;
mod transcript_relay;
pub mod wire;
mod workspace;

pub use attempt::AttemptKey;
pub use command::{NodeCommand, NodeTail, ResumeCommand, SandboxSpec};
pub use event::{
    Delivery, DeliveryClass, EventSeq, LiveAttempt, NodeEnded, NodeOutcome, RunnerEvent, Sequenced,
    SessionGauge,
};
pub use transcript_relay::{
    Cursor, FileIdentity, MirrorVerdict, TranscriptDelta, TranscriptLength, MAX_DELTA_BYTES,
};
pub use wire::{
    AgentCall, AgentReply, ConversationQuery, FileBlob, FromRunner, PrepareRun, Reply, RunPrepared,
    RunnerRequest, SessionOp, SessionProbe, ToRunner, WireDeliver,
};

use serde::{Deserialize, Serialize};

/// The version of the runner contract this build speaks. Version 2 (CORE-388)
/// carries the contract across a process boundary ([`wire`]): new requests and
/// events, the outputs and transcripts on the Fin de nœud. A peer speaking 1
/// only is refused at the opening.
pub const PROTOCOL_VERSION: u32 = 2;

/// The additive revision of [`PROTOCOL_VERSION`] this build speaks: what a
/// peer may use beyond the version itself. Each side says its own at the
/// opening and both use the lower one ([`negotiate_revision`]); a peer that
/// says none speaks revision 0, and nothing of a later revision reaches it.
///
/// - 1: the Relais de transcript ([`TranscriptDelta`], [`TranscriptLength`]).
pub const PROTOCOL_REVISION: u32 = 1;

/// The revision from which a Runner relays its transcripts while a node runs.
pub const TRANSCRIPT_RELAY_REVISION: u32 = 1;

/// The decision side opens the link with it: the versions it speaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// Every protocol version the decision side speaks, newest first.
    pub protocols: Vec<u32>,
    /// The revision of the version the decision side speaks
    /// ([`PROTOCOL_REVISION`]); 0 for a daemon that says none.
    #[serde(default)]
    pub revision: u32,
}

impl Hello {
    /// The handshake of this build: [`PROTOCOL_VERSION`] only, at
    /// [`PROTOCOL_REVISION`].
    pub fn current() -> Self {
        Self {
            protocols: vec![PROTOCOL_VERSION],
            revision: PROTOCOL_REVISION,
        }
    }
}

/// The Runner's answer: the version it chose and the name it goes by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    pub protocol: u32,
    /// How the Runner names itself (`embedded` for the one in the daemon).
    pub runner: String,
    /// The revision both sides speak ([`negotiate_revision`]); 0 for a
    /// Runner that says none.
    #[serde(default)]
    pub revision: u32,
}

/// The revision both sides speak: the lower of the two.
pub fn negotiate_revision(hello: &Hello, spoken: u32) -> u32 {
    hello.revision.min(spoken)
}

/// Why the opening handshake failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolMismatch {
    /// What the decision side offered.
    pub offered: Vec<u32>,
    /// What the Runner speaks.
    pub spoken: Vec<u32>,
}

impl std::fmt::Display for ProtocolMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "no common runner protocol version: the decision side speaks {:?}, the Runner speaks {:?}",
            self.offered, self.spoken
        )
    }
}

impl std::error::Error for ProtocolMismatch {}

/// The version both sides speak, the newest one: what a Runner answers a
/// [`Hello`] with. `Err` names both lists, readable in a log.
pub fn negotiate(hello: &Hello, spoken: &[u32]) -> Result<u32, ProtocolMismatch> {
    hello
        .protocols
        .iter()
        .filter(|v| spoken.contains(v))
        .max()
        .copied()
        .ok_or_else(|| ProtocolMismatch {
            offered: hello.protocols.clone(),
            spoken: spoken.to_vec(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_common_version_wins() {
        let hello = Hello {
            protocols: vec![2, 1],
            revision: 0,
        };
        assert_eq!(negotiate(&hello, &[1]), Ok(1));
        assert_eq!(negotiate(&hello, &[1, 2, 3]), Ok(2));
    }

    #[test]
    fn a_runner_speaking_only_a_newer_version_is_refused_with_both_lists() {
        let err = negotiate(&Hello::current(), &[3]).unwrap_err();
        assert_eq!(err.offered, vec![PROTOCOL_VERSION]);
        assert_eq!(err.spoken, vec![3]);
        assert!(err
            .to_string()
            .contains("no common runner protocol version"));
    }

    #[test]
    fn a_runner_speaking_version_one_only_is_refused_by_this_build() {
        let err = negotiate(&Hello::current(), &[1]).unwrap_err();
        assert_eq!(err.offered, vec![2]);
        assert_eq!(err.spoken, vec![1]);
        assert!(err.to_string().contains("[2]") && err.to_string().contains("[1]"));
    }

    #[test]
    fn the_handshake_round_trips_as_json() {
        let hello = Hello::current();
        let json = serde_json::to_string(&hello).unwrap();
        assert_eq!(serde_json::from_str::<Hello>(&json).unwrap(), hello);
        let welcome: Welcome =
            serde_json::from_str(r#"{"protocol":1,"runner":"embedded","later":true}"#).unwrap();
        assert_eq!(welcome.protocol, 1);
    }

    #[test]
    fn a_peer_that_says_no_revision_speaks_revision_zero_and_both_use_the_lower_one() {
        let older: Hello = serde_json::from_str(r#"{"protocols":[2]}"#).unwrap();
        assert_eq!(older.revision, 0);
        assert_eq!(negotiate_revision(&older, PROTOCOL_REVISION), 0);
        let welcome: Welcome = serde_json::from_str(r#"{"protocol":2,"runner":"r1"}"#).unwrap();
        assert_eq!(welcome.revision, 0);
        assert_eq!(
            negotiate_revision(&Hello::current(), PROTOCOL_REVISION),
            PROTOCOL_REVISION
        );
        let newer = Hello {
            protocols: vec![2],
            revision: PROTOCOL_REVISION + 5,
        };
        assert_eq!(
            negotiate_revision(&newer, PROTOCOL_REVISION),
            PROTOCOL_REVISION
        );
    }
}
