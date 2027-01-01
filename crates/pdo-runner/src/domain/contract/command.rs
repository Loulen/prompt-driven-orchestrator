//! The Commande de nœud: everything a Runner needs to launch one Tentative,
//! already resolved by the decision side. A Runner never reads the pipeline.

use std::path::PathBuf;

use pdo_harness::probes::TurnEndArming;
use pdo_harness::registry::HarnessDescriptor;
use serde::{Deserialize, Serialize};

use super::{AttemptKey, Iterations};

/// One Tentative to launch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeCommand {
    pub key: AttemptKey,
    /// The name the session goes by: the decision side addresses it by this
    /// name afterwards (its terminal, its liveness, its reap).
    pub session: String,
    /// The Run's primary repository.
    pub repo: PathBuf,
    /// The branch the Tentative works on (the Run's, or the node's own when
    /// isolated).
    #[serde(default)]
    pub branch: Option<String>,
    /// The secondary repositories the Run carries (absolute paths).
    #[serde(default)]
    pub secondary_repos: Vec<PathBuf>,
    /// The agentic profile the node runs under, when it names one.
    #[serde(default)]
    pub profile: Option<String>,
    /// The skills delivered into the working directory (names).
    #[serde(default)]
    pub skills: Vec<String>,
    /// Where the session runs: the Run's worktree or the node's sub-worktree.
    pub working_dir: PathBuf,
    /// The rendered prompt (preamble included) — for a script node, its bash
    /// body.
    pub prompt: String,
    /// What runs in the session.
    pub tail: NodeTail,
    /// `Some` when the Run is sandboxed: the session runs in its container.
    #[serde(default)]
    pub sandbox: Option<SandboxSpec>,
    /// Whether the turn-end hook is armed (turn-end auto-completion).
    #[serde(default)]
    pub turn_end_hook: bool,
    /// Whether the node is interactive: its turn end declares the `turn_ended`
    /// wait (ADR-0113), so a harness that needs a file for it gets one.
    #[serde(default)]
    pub interactive: bool,
    /// The environment of the session (the extensions' variables), exported
    /// before its tail.
    #[serde(default)]
    pub session_env: Vec<(String, String)>,
    /// How the node's iterations follow one another: which live sessions of
    /// the node this Tentative's launch stops (ADR-0050 §2). Absent, side by
    /// side: only earlier attempts of its own iteration.
    #[serde(default)]
    pub iterations: Iterations,
    /// Set for the agent of a session an extension opened (revision 13): it
    /// carries no identity of a Run, and nothing is written where it works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosted: Option<HostedLaunch>,
    /// The file that says this session never opened, on the daemon's disk:
    /// the session deletes it before anything else. Never sent to a provided
    /// Runner, whose answer deletes it.
    #[serde(skip)]
    pub unopened: Option<PathBuf>,
}

/// How the agent of a session an extension opened is launched, beyond what a
/// node's is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostedLaunch {
    /// The folder of its Run, whose `.pdo/prompts` takes what the agent reads
    /// first and the hooks of its harness; its working directory may be another
    /// one, left untouched.
    pub files_in: PathBuf,
    /// Its `PDO_LIVE_DIR`.
    pub live_dir: PathBuf,
    /// It goes back into the conversation its tail names; otherwise it starts
    /// it.
    #[serde(default)]
    pub resume: bool,
}

/// What runs in a node's session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NodeTail {
    /// An agent: its harness, model, effort and pinned session id.
    Agent {
        harness: Box<HarnessDescriptor>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        effort: Option<String>,
        #[serde(default)]
        session_id: Option<String>,
    },
    /// A bash script, with its timeout and environment.
    Script {
        timeout_secs: u64,
        #[serde(default)]
        env: Vec<(String, String)>,
    },
}

impl NodeCommand {
    /// What the session's turn end is armed for.
    pub fn turn_end(&self) -> TurnEndArming {
        TurnEndArming {
            autocomplete: self.turn_end_hook,
            interactive: self.interactive,
        }
    }
}

impl ResumeCommand {
    /// What the resumed session's turn end is armed for.
    pub fn turn_end(&self) -> TurnEndArming {
        TurnEndArming {
            autocomplete: self.turn_end_hook,
            interactive: self.interactive,
        }
    }
}

impl NodeTail {
    /// The harness name, `None` for a script.
    pub fn harness(&self) -> Option<&str> {
        match self {
            NodeTail::Agent { harness, .. } => Some(&harness.name),
            NodeTail::Script { .. } => None,
        }
    }
}

/// The resume of a Tentative's session: the same harness re-entered on its
/// pinned conversation, in the same working directory. `key` names the
/// Tentative it runs: the one it resumes, or the next one for a node resumed
/// after the loss of its Runner (ADR-0050 §2); the sessions of the earlier
/// attempts of its iteration are stopped first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeCommand {
    pub key: AttemptKey,
    pub session: String,
    pub working_dir: PathBuf,
    pub harness: Box<HarnessDescriptor>,
    /// The effort the Tentative was launched with (a resume loses it).
    #[serde(default)]
    pub effort: Option<String>,
    /// The conversation to resume, `None` for a blind continue.
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub sandbox: Option<SandboxSpec>,
    #[serde(default)]
    pub turn_end_hook: bool,
    #[serde(default)]
    pub interactive: bool,
    #[serde(default)]
    pub session_env: Vec<(String, String)>,
    /// What the resumed agent reads first, as its harness's positional
    /// prompt (ADR-0133): that its session was resumed, in place or on another
    /// Runner, what may be gone, and whether it carries on or still waits for a
    /// person. Set by `recover_node` and by the Reprise of a Run set aside;
    /// `None` only when a person opens the terminal of a dead session. A
    /// harness whose resume template has no `{prompt}` hole drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// The model it runs on, re-posed for the agent of a session (`hosted`);
    /// a node's conversation keeps its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Set for the agent of a session an extension opened (revision 13), set
    /// aside then resumed: launched without the identity of its Run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosted: Option<HostedLaunch>,
}

/// How a sandboxed session enters its Run's container.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxSpec {
    /// The harness's staging-set environment, forwarded on the exec.
    #[serde(default)]
    pub set_env: Vec<(String, String)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command() -> NodeCommand {
        NodeCommand {
            key: AttemptKey::new("r", "n", 1, 1),
            session: "pdo-r-n-1".into(),
            repo: "/repo".into(),
            branch: Some("pdo/run-r".into()),
            secondary_repos: vec![],
            profile: None,
            skills: vec!["tdd".into()],
            working_dir: "/repo/.pdo/runs/r/worktree".into(),
            prompt: "do it".into(),
            tail: NodeTail::Script {
                timeout_secs: 60,
                env: vec![("A".into(), "1".into())],
            },
            sandbox: Some(SandboxSpec::default()),
            turn_end_hook: false,
            interactive: true,
            session_env: vec![],
            iterations: Iterations::InSequence,
            hosted: Some(HostedLaunch {
                files_in: "/repo/.pdo/runs/r/worktree".into(),
                live_dir: "/repo/.pdo/runs/r/worktree/.pdo/artifacts/n/iter-1/live".into(),
                resume: true,
            }),
            unopened: None,
        }
    }

    #[test]
    fn a_node_command_round_trips_as_json() {
        let cmd = command();
        let json = serde_json::to_value(&cmd).unwrap();
        assert_eq!(json["tail"]["kind"], "script");
        assert_eq!(serde_json::from_value::<NodeCommand>(json).unwrap(), cmd);
    }

    #[test]
    fn an_unknown_field_and_a_missing_optional_are_tolerated() {
        let json = serde_json::json!({
            "key": {"run_id": "r", "node_id": "n", "iter": 1, "attempt": 1},
            "session": "pdo-r-n-1",
            "repo": "/repo",
            "working_dir": "/wt",
            "prompt": "p",
            "tail": {"kind": "agent", "harness": pdo_harness::registry::claude()},
            "added_later": 42
        });
        let cmd: NodeCommand = serde_json::from_value(json).unwrap();
        assert_eq!(cmd.tail.harness(), Some("claude"));
        assert!(cmd.sandbox.is_none());
        assert!(cmd.hosted.is_none(), "a node's agent");
        assert!(
            !cmd.interactive,
            "a Runner predating it reads not interactive"
        );
    }
}
