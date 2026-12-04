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
pub mod wire;
mod workspace;

pub use attempt::AttemptKey;
pub use command::{NodeCommand, NodeTail, ResumeCommand, SandboxSpec};
pub use event::{
    Delivery, DeliveryClass, EventSeq, LiveAttempt, NodeEnded, NodeOutcome, RunnerEvent, Sequenced,
    SessionGauge,
};
pub use wire::{
    AgentCall, AgentReply, ConversationQuery, FileBlob, FromRunner, PrepareRun, Reply, RunPrepared,
    RunnerRequest, SessionOp, SessionProbe, ToRunner, WireDeliver,
};

pub use super::build_cache::PurgeReport;
pub use super::disk::DiskReport;

use serde::{Deserialize, Serialize};

/// The newest version of the runner contract this build speaks. Version 2
/// (CORE-388) carries the contract across a process boundary ([`wire`]): new
/// requests and events, the outputs and transcripts on the Fin de nœud.
/// Version 3 (CORE-397) adds the *Purge des caches* of a Run
/// ([`RunnerRequest::PurgeCaches`]) and the *Santé du disque* a Runner sends
/// with its heartbeat ([`RunnerEvent::DiskReport`]); a link that settled on 2
/// does without them. A peer speaking 1 only is refused at the opening.
pub const PROTOCOL_VERSION: u32 = 3;

/// Every version this build speaks, newest first: a peer of the previous
/// version still opens a link.
pub const SPOKEN_PROTOCOLS: &[u32] = &[3, 2];

/// The oldest version this build speaks: what a frame says before the link
/// settled on one (the opening itself), so a peer of any spoken version reads
/// it.
pub const OLDEST_PROTOCOL: u32 = 2;

/// Whether a link settled on `protocol` carries the *Purge des caches* and the
/// *Santé du disque* of the Runner.
pub fn carries_disk(protocol: u32) -> bool {
    protocol >= 3
}

/// The decision side opens the link with it: the versions it speaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// Every protocol version the decision side speaks, newest first.
    pub protocols: Vec<u32>,
}

impl Hello {
    /// The handshake of this build: every [`SPOKEN_PROTOCOLS`].
    pub fn current() -> Self {
        Self {
            protocols: SPOKEN_PROTOCOLS.to_vec(),
        }
    }
}

/// The Runner's answer: the version it chose and the name it goes by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    pub protocol: u32,
    /// How the Runner names itself (`embedded` for the one in the daemon).
    pub runner: String,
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
        };
        assert_eq!(negotiate(&hello, &[1]), Ok(1));
        assert_eq!(negotiate(&hello, &[1, 2, 3]), Ok(2));
    }

    #[test]
    fn a_runner_speaking_only_a_newer_version_is_refused_with_both_lists() {
        let err = negotiate(&Hello::current(), &[4]).unwrap_err();
        assert_eq!(err.offered, SPOKEN_PROTOCOLS.to_vec());
        assert_eq!(err.spoken, vec![4]);
        assert!(err
            .to_string()
            .contains("no common runner protocol version"));
    }

    #[test]
    fn a_runner_speaking_version_one_only_is_refused_by_this_build() {
        let err = negotiate(&Hello::current(), &[1]).unwrap_err();
        assert_eq!(err.offered, vec![3, 2]);
        assert_eq!(err.spoken, vec![1]);
        assert!(err.to_string().contains("[3, 2]") && err.to_string().contains("[1]"));
    }

    #[test]
    fn a_runner_of_the_previous_version_opens_a_link_without_the_disk() {
        assert_eq!(negotiate(&Hello::current(), &[2]), Ok(2));
        assert!(!carries_disk(2));
        // A daemon of the previous version offers 2 only: this Runner speaks it.
        let old = Hello { protocols: vec![2] };
        assert_eq!(negotiate(&old, SPOKEN_PROTOCOLS), Ok(2));
        assert_eq!(negotiate(&Hello::current(), SPOKEN_PROTOCOLS), Ok(3));
        assert!(carries_disk(PROTOCOL_VERSION));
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
}
