//! The runner contract across a process boundary (protocol 2): the frames the
//! daemon's end ([`ToRunner`]) and a Runner in another process
//! ([`FromRunner`]) exchange, and the requests that cross it.
//!
//! Only coarse operations travel: a launch, a delivery, a session gesture, the
//! preparation of a Run's cloned workspace. The reads of the decision side are
//! answered by the daemon's mirror of the Run's worktree, never on the wire.
//! Every frame is serde; an unknown field is ignored, an added one optional.

use std::path::PathBuf;

use pdo_workspace::domain::provisioning::{ProvisioningPlan, ProvisioningRules, ScopedRules};
use serde::{Deserialize, Serialize};

pub use super::codec::{
    b64, check_frame, check_message, from_frame, mark_daemon_url, to_frame, to_frame_in,
    FrameTooLarge, DAEMON_URL, MAX_FRAME_BYTES, MAX_MESSAGE_BYTES,
};
pub use super::workspace::{
    ConversationQuery, PrepareRun, RunPrepared, WireDeliver, WireEnsured, WireSubWorktreeState,
};
use super::{AttemptKey, EventSeq, Hello, NodeCommand, ResumeCommand, Sequenced};

/// A request's number on its link, from 1: its reply carries it back.
pub type RequestId = u64;

/// A terminal stream's number on its link: one browser connection to one session.
pub type StreamId = u64;

/// What the daemon sends a Runner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "to_runner", rename_all = "snake_case")]
pub enum ToRunner {
    /// A request the Runner answers with [`FromRunner::Reply`].
    Request {
        id: RequestId,
        request: Box<RunnerRequest>,
    },
    /// The daemon applied event `seq`: never send it again.
    Ack { seq: EventSeq },
    /// The answer to an [`AgentCall`].
    AgentReply(AgentReply),
    /// Keystrokes for a terminal stream (best-effort).
    TerminalInput {
        stream: StreamId,
        #[serde(with = "b64")]
        bytes: Vec<u8>,
    },
    /// The browser's terminal changed size.
    TerminalResize {
        stream: StreamId,
        cols: u16,
        rows: u16,
    },
    /// The browser left the terminal: detach.
    TerminalClose { stream: StreamId },
    /// The answer to a [`FromRunner::TranscriptDelta`] (revision 1).
    TranscriptLength(super::TranscriptLength),
    /// The Runner is drained (ADR-0133): every Run left it, or stays. A
    /// Runner draining on its stop signal stops; any other ignores it.
    /// Revision 3.
    Drained,
    /// A frame of a port stream ([`super::PortFrame`], revision 7).
    Port(super::PortFrame),
}

/// What a Runner sends the daemon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "from_runner", rename_all = "snake_case")]
pub enum FromRunner {
    /// The answer to request `id`: its value, or why it failed.
    Reply { id: RequestId, reply: Reply },
    /// An event of the contract, numbered by the Runner.
    Event(Sequenced),
    /// A call an agent made to the daemon's API, relayed.
    AgentCall(AgentCall),
    /// A chunk of a terminal stream (best-effort).
    TerminalOutput {
        stream: StreamId,
        #[serde(with = "b64")]
        bytes: Vec<u8>,
    },
    /// The terminal stream ended on the Runner's side (the session is gone).
    TerminalClosed { stream: StreamId },
    /// What a live Tentative's transcript gained (best-effort, revision 1).
    TranscriptDelta(super::TranscriptDelta),
    /// The Runner got its stop signal (ADR-0133): it takes no new launch,
    /// and waits for its Runs to be set aside, a node at work given
    /// `turn_delay_ms` to end its turn, until [`ToRunner::Drained`].
    /// Revision 3.
    Draining { turn_delay_ms: u64 },
    /// A frame of a port stream ([`super::PortFrame`], revision 7).
    Port(super::PortFrame),
}

/// A request's outcome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Reply {
    Ok {
        #[serde(default)]
        value: serde_json::Value,
    },
    Err {
        message: String,
    },
}

impl Reply {
    pub fn ok(value: impl Serialize) -> Self {
        Reply::Ok {
            value: serde_json::to_value(value).unwrap_or(serde_json::Value::Null),
        }
    }

    pub fn err(message: impl std::fmt::Display) -> Self {
        Reply::Err {
            message: format!("{message:#}"),
        }
    }

    pub fn from_result<T: Serialize>(result: anyhow::Result<T>) -> Self {
        match result {
            Ok(value) => Reply::ok(value),
            Err(e) => Reply::Err {
                message: format!("{e:#}"),
            },
        }
    }
}

/// A coarse operation the daemon asks a Runner. Paths are the Runner's own:
/// the daemon translates its mirror's paths before sending.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum RunnerRequest {
    /// Open the link: the versions the daemon speaks.
    Hello(Hello),
    /// Clone a Run's workspace; answered with [`RunPrepared`].
    PrepareRun(PrepareRun),
    /// Clone a secondary repository of a Run, detached at its pin.
    CreateSecondarySnapshot {
        url: String,
        dest: PathBuf,
        sha: String,
        #[serde(default)]
        git_env: Vec<(String, String)>,
    },
    /// Remove a secondary snapshot.
    RemoveSecondarySnapshot { dest: PathBuf },
    /// Write the files the daemon wrote for a launch (its inputs, the
    /// delivered skills) where the Runner does not have them yet.
    Seed {
        run_id: String,
        files: Vec<FileBlob>,
        /// The skills among `files` the Runner excludes from git (CORE-507).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skills: Option<super::workspace::SeededSkills>,
    },
    /// Launch one Tentative; answered with its `NodeLaunched`.
    LaunchNode(NodeCommand),
    /// Launch a Run's Pipeline Manager.
    LaunchInfra(NodeCommand),
    /// Re-enter a Tentative's session.
    ResumeNode(ResumeCommand),
    /// Where the Runner keeps the conversation a resume of a Tentative
    /// would re-enter; answered with its path on the Runner, or null when
    /// none is written there.
    Conversation(ConversationQuery),
    /// Commit everything `working_dir` holds that git does not ignore on
    /// top of its HEAD (its index, branch and files untouched), and push it
    /// to the Run's remote as the hidden ref `git_ref` (ADR-0133); answered
    /// with [`PushedResumePoint`]: the commit, and the annex conversations
    /// of `conversation` (the node's, when it has one) for the daemon's
    /// mirror. Revision 2: never sent to a Runner that did not say it
    /// speaks it.
    PushResumePoint {
        run_id: String,
        working_dir: PathBuf,
        git_ref: String,
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        conversation: Option<ConversationQuery>,
    },
    /// Put into `working_dir` the newest of the hidden refs `refs` that
    /// carries its HEAD (ADR-0133); answered with the commit restored, or
    /// null when none applies. Revision 2.
    RestoreResumePoint {
        run_id: String,
        working_dir: PathBuf,
        refs: Vec<String>,
    },
    /// Write the conversation the daemon's mirror holds of a Tentative where
    /// `harness` reads the conversations of `working_dir` on the Runner
    /// (ADR-0133): `files`, relative to that folder, over what is there.
    /// Revision 2.
    WriteConversation {
        run_id: String,
        harness: String,
        working_dir: PathBuf,
        /// The node's frozen Claude projects folder (on the Runner), when it
        /// has its own; `None`: the Runner's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        claude_root: Option<PathBuf>,
        files: Vec<FileBlob>,
    },
    /// Make an isolated node's sub-worktree usable; answered with
    /// [`WireEnsured`].
    EnsureSubWorktree {
        repo: PathBuf,
        dir: PathBuf,
        sub_branch: String,
        base_branch: String,
        #[serde(default)]
        previous_base_sha: Option<String>,
    },
    /// What state a sub-worktree is in; answered with [`WireSubWorktreeState`].
    ClassifySubWorktree {
        repo: PathBuf,
        dir: PathBuf,
        sub_branch: String,
        base_branch: String,
    },
    /// Remove a sub-worktree a failed launch left behind.
    ReapOrphanSubWorktree {
        repo: PathBuf,
        dir: PathBuf,
        sub_branch: String,
    },
    /// Provision an isolated node's sub-worktree.
    ProvisionNodeWorktree {
        repo: PathBuf,
        worktree: PathBuf,
        inherited: Vec<ScopedRules>,
        node_rules: ProvisioningRules,
        git_ref: String,
    },
    /// Provision what `plan` names and `worktree` lacks.
    ProvisionMissing {
        repo: PathBuf,
        worktree: PathBuf,
        plan: ProvisioningPlan,
    },
    /// Deliver a Tentative's work and push the Run's branch; answered with the
    /// Fin de nœud (outputs and transcripts included).
    DeliverNode(WireDeliver),
    /// One gesture on, or probe of, a session.
    Session { session: String, op: SessionOp },
    /// Which of the candidates still hold a session.
    Inventory {
        candidates: Vec<(AttemptKey, String)>,
    },
    /// Give a Tentative's launch claim back.
    Release { key: AttemptKey },
    /// Forget a Run (archived, forgotten) and remove its workspace.
    ForgetRun { run_id: String },
    /// The Runs the daemon entrusts to this Runner, each live or ended: it
    /// tidies every other one (ADR-0136). Answered at once. Revision 6.
    EntrustedRuns { runs: Vec<super::EntrustedRun> },
    /// Remove the *Caches de build* of a Run's cloned workspace; answered
    /// with its [`PurgeReport`](crate::domain::build_cache::PurgeReport), in
    /// the Runner's paths. Protocol 3: never sent on a link that settled on 2.
    PurgeCaches { run_id: String },
    /// What the Run's clone holds that its remote does not (`pushed`: known pushed). Revision 9.
    CloneState { run_id: String, pushed: Vec<String> },
    /// Send every reliable event not yet acknowledged again.
    ResendUnacknowledged,
    /// Attach a terminal stream to a session.
    TerminalOpen {
        stream: StreamId,
        session: String,
        cols: u16,
        rows: u16,
    },
    /// Open a port stream ([`super::PortOpen`], revision 7).
    PortOpen(super::PortOpen),
}

/// A gesture on, or a probe of, one session: the session context's own
/// operations on tmux, run on the Runner's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SessionOp {
    /// Whether it exists; answered with a bool.
    Alive,
    /// Its visible pane; answered with the text or null.
    Capture,
    Kill,
    /// Type `text` then Enter, as keystrokes.
    SendKeys {
        text: String,
    },
    /// `text` as one bracketed paste, then Enter.
    Paste {
        text: String,
    },
    /// `text` as one bracketed paste, without Enter; answered with a bool.
    PasteWithoutEnter {
        text: String,
    },
    /// Press Enter; answered with a bool.
    PressEnter,
    /// Press the key of this tmux name, one PDO presses (an answer, an
    /// interrupt); answered with a bool (`false` for any other key).
    SendKey {
        key: String,
    },
    /// Type `text` literally, without Enter; answered with a bool.
    TypeText {
        text: String,
    },
    /// Kill a Tentative's session and give its iteration's launch claims
    /// back (the daemon froze its pane first).
    ReapNode {
        run_id: String,
        node_id: String,
        iter: i64,
    },
    /// Stop a session the Runner declared (CORE-502) only if it still runs
    /// the declared Tentative: its environment's attempt is `attempt` (none
    /// when `None`). A Tentative launched since under the same name is never
    /// touched. Answered with whether it was stopped. Revision 4.
    StopDeclared {
        #[serde(default)]
        attempt: Option<u32>,
    },
}

/// What a Runner answers a [`RunnerRequest::PushResumePoint`] (ADR-0133):
/// the commit pushed, and the annex conversations of the node's
/// conversation (`claude`'s subagents), relative to its conversation
/// folder: the live relay of the mirror only follows its transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushedResumePoint {
    pub commit: String,
    #[serde(default)]
    pub annexes: Vec<FileBlob>,
}

/// One file shipped across the link: its path relative to the root the
/// message names, its content, or the target of a symbolic link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileBlob {
    pub path: String,
    #[serde(with = "b64", default)]
    pub bytes: Vec<u8>,
    /// The content is gzip-compressed (a transcript).
    #[serde(default)]
    pub gzip: bool,
    /// The file is a symbolic link to this target.
    #[serde(default)]
    pub link: Option<String>,
    /// Overwrite a file the receiver already has (the daemon's inputs of a
    /// Run); otherwise only a missing file is written.
    #[serde(default)]
    pub overwrite: bool,
    /// The path is a directory, made even when empty (the output folders a
    /// script node writes into).
    #[serde(default)]
    pub dir: bool,
}

/// One HTTP call an agent made to the daemon's API, as the Runner relays it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentCall {
    /// The Runner's number for the call: the reply carries it back.
    pub id: u64,
    pub method: String,
    /// Path and query.
    pub path: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(with = "b64", default)]
    pub body: Vec<u8>,
}

/// The daemon's answer to an [`AgentCall`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentReply {
    pub id: u64,
    pub status: u16,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(with = "b64", default)]
    pub body: Vec<u8>,
}

/// What a Runner reports about one of its sessions with its heartbeat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionProbe {
    pub session: String,
    pub alive: bool,
    /// When it last wrote to its terminal, epoch milliseconds.
    #[serde(default)]
    pub last_output_ms: Option<u64>,
    /// When it died, epoch milliseconds.
    #[serde(default)]
    pub closed_ms: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::contract::{NodeTail, RunnerEvent, TranscriptDelta, TranscriptLength};
    use pdo_workspace::domain::commit_identity::CommitIdentity;
    use pdo_workspace::domain::worktree_layout::DeliveryNames;

    fn key() -> AttemptKey {
        AttemptKey::new("r", "n", 1, 1)
    }

    fn every_request() -> Vec<RunnerRequest> {
        let command = NodeCommand {
            key: key(),
            session: "pdo-r-n-iter-1".into(),
            repo: "/w".into(),
            branch: None,
            secondary_repos: vec![],
            profile: None,
            skills: vec![],
            working_dir: "/w/.pdo/runs/r/worktree".into(),
            prompt: "p".into(),
            tail: NodeTail::Script {
                timeout_secs: 1,
                env: vec![],
            },
            sandbox: None,
            turn_end_hook: false,
            interactive: false,
            session_env: vec![],
            iterations: crate::domain::contract::Iterations::InSequence,
        };
        vec![
            RunnerRequest::Hello(Hello::current()),
            RunnerRequest::PrepareRun(PrepareRun {
                run_id: "r".into(),
                clone_url: "/bare.git".into(),
                branch: "pdo/run-r".into(),
                fork_sha: Some("abc".into()),
                git_env: vec![("GIT_X".into(), "1".into())],
                identity: CommitIdentity::default(),
                reset_to: Some("abc".into()),
            }),
            RunnerRequest::CreateSecondarySnapshot {
                url: "/s.git".into(),
                dest: "/w/.pdo/runs/r/repos/s".into(),
                sha: "def".into(),
                git_env: vec![],
            },
            RunnerRequest::Seed {
                run_id: "r".into(),
                files: vec![FileBlob {
                    path: ".pdo/artifacts/_input/output.md".into(),
                    bytes: b"hi".to_vec(),
                    gzip: false,
                    link: None,
                    overwrite: true,
                    dir: false,
                }],
                skills: Some(super::super::workspace::SeededSkills {
                    worktree: ".pdo/runs/r/nodes/w/iter-1".into(),
                    paths: vec![".agents/skills/tdd".into()],
                }),
            },
            RunnerRequest::LaunchNode(command.clone()),
            RunnerRequest::LaunchInfra(command),
            RunnerRequest::EnsureSubWorktree {
                repo: "/w".into(),
                dir: "/w/d".into(),
                sub_branch: "s".into(),
                base_branch: "b".into(),
                previous_base_sha: None,
            },
            RunnerRequest::DeliverNode(WireDeliver {
                key: key(),
                run_worktree: "/w/a".into(),
                node_worktree: "/w/a".into(),
                isolated: false,
                sub_branch: String::new(),
                spawn_base: None,
                identity: CommitIdentity::default(),
                session_id: Some("sid".into()),
                harness: Some("pi".into()),
                names: Some(DeliveryNames {
                    run: "Auto implement-loop".into(),
                    node: Some("Spec writer".into()),
                }),
            }),
            RunnerRequest::Session {
                session: "pdo-r-n-iter-1".into(),
                op: SessionOp::Paste { text: "go".into() },
            },
            RunnerRequest::Inventory {
                candidates: vec![(key(), "pdo-r-n-iter-1".into())],
            },
            RunnerRequest::Conversation(ConversationQuery {
                run_id: "r".into(),
                harness: "claude".into(),
                working_dir: "/w/a".into(),
                claude_root: None,
                session_id: Some("sid".into()),
            }),
            RunnerRequest::TerminalOpen {
                stream: 3,
                session: "pdo-r-n-iter-1".into(),
                cols: 80,
                rows: 24,
            },
            RunnerRequest::PurgeCaches { run_id: "r".into() },
            RunnerRequest::CloneState {
                run_id: "r".into(),
                pushed: vec!["abc".into()],
            },
        ]
    }

    #[test]
    fn every_request_round_trips_as_a_runner_frame() {
        for (id, request) in every_request().into_iter().enumerate() {
            let sent = ToRunner::Request {
                id: id as u64,
                request: Box::new(request),
            };
            let back: ToRunner = from_frame(to_frame(&sent)).unwrap();
            assert_eq!(back, sent);
        }
    }

    #[test]
    fn every_runner_message_round_trips_as_a_runner_frame() {
        let messages = vec![
            FromRunner::Reply {
                id: 1,
                reply: Reply::ok(RunPrepared {
                    workspace_root: "/runner/r".into(),
                    took_ms: Some(1200),
                    reference: Some("fetched".into()),
                }),
            },
            FromRunner::Reply {
                id: 2,
                reply: Reply::err("no such branch"),
            },
            FromRunner::Event(Sequenced {
                seq: 4,
                event: RunnerEvent::CompletionRequested {
                    key: key(),
                    call: Some(AgentCall {
                        id: 9,
                        method: "POST".into(),
                        path: "/runs/r/nodes/n/done".into(),
                        headers: vec![("authorization".into(), "Bearer t".into())],
                        body: b"{}".to_vec(),
                    }),
                    files: vec![],
                },
            }),
            FromRunner::AgentCall(AgentCall {
                id: 10,
                method: "GET".into(),
                path: "/health".into(),
                headers: vec![],
                body: vec![],
            }),
            FromRunner::TerminalOutput {
                stream: 3,
                bytes: vec![0, 27, 255],
            },
            FromRunner::TerminalClosed { stream: 3 },
            FromRunner::TranscriptDelta(TranscriptDelta {
                key: key(),
                harness: "claude".into(),
                working_dir: "/runner/r/.pdo/runs/r/worktree".into(),
                file: "sid.jsonl".into(),
                offset: 12,
                restart: false,
                gzip: vec![31, 139],
                last: false,
            }),
        ];
        for message in messages {
            let back: FromRunner = from_frame(to_frame(&message)).unwrap();
            assert_eq!(back, message);
        }
        let to = vec![
            ToRunner::Ack { seq: 4 },
            ToRunner::AgentReply(AgentReply {
                id: 10,
                status: 200,
                headers: vec![],
                body: b"ok".to_vec(),
            }),
            ToRunner::TerminalInput {
                stream: 3,
                bytes: b"\r".to_vec(),
            },
            ToRunner::TerminalResize {
                stream: 3,
                cols: 100,
                rows: 30,
            },
            ToRunner::TerminalClose { stream: 3 },
            ToRunner::TranscriptLength(TranscriptLength {
                key: key(),
                file: "sid.jsonl".into(),
                length: 40,
                accepted: false,
                restart: false,
            }),
        ];
        for message in to {
            let back: ToRunner = from_frame(to_frame(&message)).unwrap();
            assert_eq!(back, message);
        }
    }

    #[test]
    fn the_daemons_url_is_marked_for_the_runner_to_write_its_own() {
        let text = "curl http://localhost:7000/runs and http://127.0.0.1:7000/x, not :70001";
        assert_eq!(
            mark_daemon_url(text, 7000),
            format!("curl {DAEMON_URL}/runs and {DAEMON_URL}/x, not :70001")
        );
    }

    #[test]
    fn bytes_travel_as_base64() {
        let json = serde_json::to_value(FromRunner::TerminalOutput {
            stream: 1,
            bytes: b"hi".to_vec(),
        })
        .unwrap();
        assert_eq!(json["bytes"], "aGk=");
    }

    #[test]
    fn an_unknown_field_is_ignored_and_a_frame_of_another_version_refused() {
        let frame = pdo_extension_api::RunnerFrame {
            protocol: crate::PROTOCOL_VERSION,
            body: serde_json::json!({
                "to_runner": "ack", "seq": 3, "added_later": true
            }),
        };
        assert_eq!(
            from_frame::<ToRunner>(frame).unwrap(),
            ToRunner::Ack { seq: 3 }
        );
        let old = pdo_extension_api::RunnerFrame {
            protocol: 1,
            body: serde_json::json!({ "to_runner": "ack", "seq": 3 }),
        };
        let err = from_frame::<ToRunner>(old).unwrap_err();
        assert!(err.contains("protocol 1"), "{err}");
    }

    #[test]
    fn a_frame_of_the_previous_version_is_read_and_one_is_written_in_it() {
        let frame = to_frame_in(2, &ToRunner::Ack { seq: 3 });
        assert_eq!(frame.protocol, 2);
        assert_eq!(
            from_frame::<ToRunner>(frame).unwrap(),
            ToRunner::Ack { seq: 3 }
        );
    }
}
