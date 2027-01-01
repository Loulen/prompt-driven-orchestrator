//! The runner contract: the messages the decision side of a Run and a Runner
//! exchange, and the protocol version they open with.
//!
//! Every message is serde, so a transport other than the in-memory one can
//! carry it unchanged. A field added later is optional and an unknown field is
//! ignored, so a minor change never breaks a peer; a breaking change bumps
//! [`PROTOCOL_VERSION`] and the opening handshake refuses a peer that does not
//! speak it ([`negotiate`]).

mod attempt;
mod clone_state;
mod codec;
mod command;
mod event;
mod port_stream;
pub mod private_dir;
mod secrets;
mod session_op;
mod transcript_relay;
pub mod wire;
mod workspace;

pub use attempt::{AttemptKey, Iterations};
pub use clone_state::{CloneCommit, CloneState};
pub use command::{HostedLaunch, NodeCommand, NodeTail, ResumeCommand, SandboxSpec};
pub use event::{
    Delivery, DeliveryClass, EventSeq, LiveAttempt, NodeEnded, NodeOutcome, RunnerEvent, Sequenced,
    SessionGauge,
};
pub use port_stream::{PortFrame, PortOpen, PORT_CHUNK_BYTES, PORT_WINDOW};
pub use transcript_relay::{
    Chunk, Cursor, FileIdentity, MirrorVerdict, TranscriptDelta, TranscriptLength, MAX_DELTA_BYTES,
};
pub use wire::{
    AgentCall, AgentReply, ConversationQuery, FileBlob, FromRunner, PrepareRun, PushedResumePoint,
    Reply, RunPrepared, RunnerRequest, SecretOp, SecretValue, SessionOp, SessionProbe, ToRunner,
    WireDeliver,
};
pub use workspace::SeededSkills;

pub use super::build_cache::PurgeReport;
pub use super::disk::DiskReport;
pub use super::end_of_run::{EntrustedRun, EntrustedState};
pub use super::harness_versions::HarnessVersions;
pub use super::host_diagnostics::HostDiagnostics;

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

/// The additive revision this build speaks, whatever version of
/// [`SPOKEN_PROTOCOLS`] the link settles on: what a peer may use beyond the
/// version itself. Each side says its own at the
/// opening and both use the lower one ([`negotiate_revision`]); a peer that
/// says none speaks revision 0, and nothing of a later revision reaches it.
///
/// - 1: the Relais de transcript ([`TranscriptDelta`], [`TranscriptLength`]).
/// - 2: the Point de reprise (ADR-0133): [`RunnerRequest::PushResumePoint`],
///   [`RunnerRequest::RestoreResumePoint`], [`RunnerRequest::WriteConversation`]
///   and the first message of a [`ResumeCommand`].
/// - 3: the Drain (ADR-0133): [`FromRunner::Draining`], [`ToRunner::Drained`],
///   [`Welcome::inherited_sessions_stopped`] and [`Welcome::instance`].
/// - 4: the relay of a live Tentative's outputs ([`RunnerEvent::OutputsChanged`]).
/// - 5: the live sessions a Runner declares in its [`Welcome`]
///   ([`DeclaredSession`]).
/// - 6: the Runs the daemon entrusts to a Runner
///   ([`RunnerRequest::EntrustedRuns`], ADR-0136): the Runner stops what
///   concerns any other Run (*Ménage de fin de Run*); the diagnostics of the
///   Runner's machine ([`HostDiagnostics`]) with its sessions' probes and the
///   death of a session.
/// - 7: the port stream of a mount de port ([`PortOpen`], [`PortFrame`]):
///   the daemon reaches the app of a Run on the Runner's loopback.
/// - 8: the last delta of a Tentative ([`TranscriptDelta::last`]): once its
///   session stopped, what its transcript gained since the Fin de nœud.
/// - 9: the state of a Run's clone ([`RunnerRequest::CloneState`]): what it
///   holds that its remote does not, read before an archive deletes it.
/// - 10: the versions of the harnesses the Runner carries
///   ([`Welcome::harnesses`], [`RunnerEvent::HarnessVersions`]).
/// - 11: the Dossier privé of a Run: the Runner makes it before the Run's
///   sessions, writes its path where a variable marks it
///   ([`private_dir::RUN_PRIVATE_DIR`]), and removes it with the Run. The
///   Secrets confiés it holds ([`RunnerRequest::Secrets`]), erased once the
///   Run ended.
/// - 12: a Run without a repository: a [`PrepareRun`] without `clone_url`,
///   answered with the Run's own folder.
/// - 13: the Run of a session an extension opened: a [`NodeCommand`] with
///   [`NodeCommand::hosted`], a [`ResumeCommand`] with
///   [`ResumeCommand::hosted`].
pub const PROTOCOL_REVISION: u32 = 13;

/// The revision from which a Runner launches the agent of a session
/// ([`NodeCommand::hosted`], [`ResumeCommand::hosted`]): an older one would launch it as a node's.
pub const SESSION_RUN_REVISION: u32 = 13;

/// The revision from which a Runner prepares a Run without a repository
/// ([`PrepareRun::clone_url`]): an older one is never given such a Run.
pub const NO_REPOSITORY_REVISION: u32 = 12;

/// The revision from which a Runner opens port streams ([`PortOpen`]): a
/// mount de port of a Run on an older Runner is a 502 that says so.
pub const PORT_STREAM_REVISION: u32 = 7;

/// The revision from which a Runner relays its transcripts while a node runs.
pub const TRANSCRIPT_RELAY_REVISION: u32 = 1;

/// The revision from which a Runner keeps a Point de reprise: it pushes a
/// node's work in progress on a hidden ref, restores it on another clone,
/// and takes a conversation from the daemon's mirror.
pub const RESUME_POINT_REVISION: u32 = 2;

/// The revision from which a Runner announces its Drain on its stop signal
/// and the daemon tells it once drained.
pub const DRAIN_REVISION: u32 = 3;

/// The revision from which a Runner relays the outputs (every port folder
/// of the iteration) of a live Tentative ([`RunnerEvent::OutputsChanged`]):
/// a daemon below it never receives the event.
pub const OUTPUTS_RELAY_REVISION: u32 = 4;

/// Whether a link settled on `revision` carries the outputs of a live
/// Tentative.
pub fn carries_outputs(revision: u32) -> bool {
    revision >= OUTPUTS_RELAY_REVISION
}

/// The revision from which a Runner declares its live sessions at the opening
/// of a link ([`Welcome::sessions`]).
pub const SESSIONS_DECLARED_REVISION: u32 = 5;

/// The revision from which a Runner sends the diagnostics of its machine
/// (memory, swap, tmux server) with its probes
/// ([`RunnerEvent::SessionsProbe`]) and with the death of a session
/// ([`RunnerEvent::SessionEnded`]): what the cause of a session's death says
/// of the machine that hosted it.
pub const HOST_DIAGNOSTICS_REVISION: u32 = 6;

/// The revision from which the daemon tells a Runner the Runs it entrusts
/// to it ([`RunnerRequest::EntrustedRuns`]): a Runner below it is never told.
pub const ENTRUSTED_RUNS_REVISION: u32 = 6;

/// The revision from which a Runner sends the last delta of a Tentative
/// ([`TranscriptDelta::last`]): a peer below it keeps the Fin de nœud alone.
pub const LAST_DELTA_REVISION: u32 = 8;

/// The revision from which a Runner tells the state of a Run's clone
/// ([`RunnerRequest::CloneState`]): a peer below it is never asked, and its
/// Run's work is not retained.
pub const CLONE_STATE_REVISION: u32 = 9;

/// The revision from which a Runner declares the versions of its harnesses
/// ([`Welcome::harnesses`], [`RunnerEvent::HarnessVersions`]): a peer below
/// it declares none, and is never sent the event.
pub const HARNESS_VERSIONS_REVISION: u32 = 10;

/// The revision from which a Runner carries the Dossier privé of a Run
/// ([`private_dir::RUN_PRIVATE_DIR`]): a launch that names it is refused before.
pub const PRIVATE_DIR_REVISION: u32 = 11;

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
    /// The handshake of this build: every [`SPOKEN_PROTOCOLS`], at
    /// [`PROTOCOL_REVISION`].
    pub fn current() -> Self {
        Self {
            protocols: SPOKEN_PROTOCOLS.to_vec(),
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
    /// How many sessions a previous process left on the Runner's root,
    /// stopped before it opened its link (ADR-0133); `None` from a Runner
    /// that stops none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherited_sessions_stopped: Option<u32>,
    /// Which process of the Runner answers (its **Instance**, ADR-0133): a
    /// new one at each start of `pdo runner`, the same over every link that
    /// process opens. A Runner drained on its stop signal takes Runs again
    /// once a new Instance links. `None` from a Runner that says none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    /// The node sessions alive on the Runner when the link opened, each with
    /// its Tentative (revision 5): what a daemon that presumed the Runner lost
    /// reattaches or stops. Empty from a Runner that declares nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<DeclaredSession>,
    /// The versions of the harnesses installed on the Runner (revision 10),
    /// as its last probe read them; `None` from a Runner that declares none
    /// (an older one, or one whose first probe has not ended: its
    /// [`RunnerEvent::HarnessVersions`] follows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harnesses: Option<HarnessVersions>,
}

/// A node session a Runner declares at the opening of a link: its name, and
/// the Tentative its environment carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclaredSession {
    pub session: String,
    pub run_id: String,
    pub node_id: String,
    pub iter: i64,
    /// The attempt the session carries; `None` for a session launched before
    /// sessions carried it, which counts as an earlier Tentative.
    #[serde(default)]
    pub attempt: Option<u32>,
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
        let old = Hello {
            protocols: vec![2],
            revision: 1,
        };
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
        assert!(
            welcome.sessions.is_empty(),
            "a Runner that declares nothing"
        );
    }

    #[test]
    fn a_welcome_declares_its_sessions_with_their_tentative_or_none() {
        let welcome = Welcome {
            protocol: PROTOCOL_VERSION,
            runner: "r1".into(),
            revision: SESSIONS_DECLARED_REVISION,
            inherited_sessions_stopped: None,
            instance: None,
            harnesses: None,
            sessions: vec![
                DeclaredSession {
                    session: "pdo-r-w-iter-1".into(),
                    run_id: "r".into(),
                    node_id: "w".into(),
                    iter: 1,
                    attempt: Some(2),
                },
                DeclaredSession {
                    session: "pdo-r-v-iter-3".into(),
                    run_id: "r".into(),
                    node_id: "v".into(),
                    iter: 3,
                    attempt: None,
                },
            ],
        };
        let json = serde_json::to_string(&welcome).unwrap();
        assert_eq!(serde_json::from_str::<Welcome>(&json).unwrap(), welcome);
        let unmarked: DeclaredSession = serde_json::from_str(
            r#"{"session":"pdo-r-v-iter-3","run_id":"r","node_id":"v","iter":3}"#,
        )
        .unwrap();
        assert_eq!(unmarked.attempt, None);
        // Nothing declared: the field stays off the wire, as before.
        let bare = Welcome {
            sessions: vec![],
            ..welcome
        };
        assert!(!serde_json::to_string(&bare).unwrap().contains("sessions"));
    }

    #[test]
    fn a_welcome_declares_the_versions_of_its_harnesses_or_leaves_the_field_out() {
        let harnesses: HarnessVersions = [
            ("claude".to_string(), "2.1.355 (Claude Code)".to_string()),
            ("pi".to_string(), "0.85.1".to_string()),
        ]
        .into();
        let welcome = Welcome {
            protocol: PROTOCOL_VERSION,
            runner: "r1".into(),
            revision: HARNESS_VERSIONS_REVISION,
            inherited_sessions_stopped: None,
            instance: None,
            sessions: vec![],
            harnesses: Some(harnesses.clone()),
        };
        let json = serde_json::to_value(&welcome).unwrap();
        assert_eq!(json["harnesses"]["claude"], "2.1.355 (Claude Code)");
        assert_eq!(serde_json::from_value::<Welcome>(json).unwrap(), welcome);
        // A Runner that declares nothing: the field stays off the wire, and
        // reads back as none.
        let bare = Welcome {
            harnesses: None,
            ..welcome.clone()
        };
        let json = serde_json::to_string(&bare).unwrap();
        assert!(!json.contains("harnesses"), "{json}");
        assert_eq!(
            serde_json::from_str::<Welcome>(&json).unwrap().harnesses,
            None
        );
        // A daemon of an earlier revision reads the Welcome without it.
        #[derive(Deserialize)]
        struct EarlierWelcome {
            protocol: u32,
            runner: String,
            #[serde(default)]
            revision: u32,
        }
        let earlier: EarlierWelcome =
            serde_json::from_value(serde_json::to_value(&welcome).unwrap()).unwrap();
        assert_eq!(
            (earlier.protocol, earlier.runner.as_str(), earlier.revision),
            (PROTOCOL_VERSION, "r1", HARNESS_VERSIONS_REVISION)
        );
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

    #[test]
    fn the_outputs_relay_only_on_a_link_at_revision_four() {
        let older = Hello {
            protocols: SPOKEN_PROTOCOLS.to_vec(),
            revision: DRAIN_REVISION,
        };
        assert!(!carries_outputs(negotiate_revision(
            &older,
            PROTOCOL_REVISION
        )));
        assert!(carries_outputs(negotiate_revision(
            &Hello::current(),
            PROTOCOL_REVISION
        )));
    }
}
