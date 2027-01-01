//! What the Agent de support needs from the outside world: which agent a
//! choice resolves to, the Runs that execute it, the instance's idle timeout,
//! the time, the skills it receives, the public repository of the core.

use std::path::Path;

use std::time::Duration;

use chrono::{DateTime, Utc};
use pdo_extension_api::{AssignmentRefusal, HostedRefusal};
use pdo_harness::domain::agent_choice::AgentChoice;
use pdo_harness::registry::HarnessDescriptor;
use pdo_kernel::Actor;

use crate::application::ports::BoxFuture;
use crate::domain::settings::DEFAULT_SUPPORT_IDLE_TIMEOUT;
pub use crate::domain::support_run::{NotOpened, SupportOpening, SupportPlace};

/// The agent a choice resolves to: its harness, its model and
/// effort, and the name the choice goes by.
#[derive(Debug, Clone)]
pub struct ResolvedAgent {
    pub harness: HarnessDescriptor,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The profile's name, or `Custom`.
    pub label: String,
}

/// Why a choice resolves to no agent that can run here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoiceRefusal {
    /// `Inherit`: an Agent de support has no tier to inherit from.
    Inherit,
    /// No profile has this id.
    UnknownProfile(String),
    /// No harness has this name.
    UnknownHarness(String),
    /// Its agent would run on the daemon's machine, where the harness's
    /// binary is not installed.
    NotInstalled(String),
    /// The agentic profiles could not be read.
    Unreadable(String),
}

impl std::fmt::Display for ChoiceRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChoiceRefusal::Inherit => {
                write!(f, "a support agent needs a profile or a harness, not `inherit`")
            }
            ChoiceRefusal::UnknownProfile(id) => write!(f, "no agentic profile `{id}`"),
            ChoiceRefusal::UnknownHarness(name) => write!(f, "unknown harness `{name}`"),
            ChoiceRefusal::NotInstalled(name) => write!(
                f,
                "the harness `{name}` is not installed on this machine: install it, or choose another agent"
            ),
            ChoiceRefusal::Unreadable(why) => {
                write!(f, "the agentic profiles could not be read: {why}")
            }
        }
    }
}

/// Resolve a choice of agent. Implemented by the composition root over the
/// agentic profiles, the harness registry and the binary probe.
pub trait SupportAgents: Send + Sync {
    /// The agent `choice` runs: a profile's combination or the custom one,
    /// with the instance's default model for its harness when it names none.
    fn resolve<'a>(
        &'a self,
        choice: &'a AgentChoice,
    ) -> BoxFuture<'a, Result<ResolvedAgent, ChoiceRefusal>>;

    /// Whether `harness` is installed on the daemon's machine.
    fn installed(&self, harness: &HarnessDescriptor) -> bool;

    /// How long an agent goes without input before it asks « Still there? »:
    /// the instance's setting, read at every tick of the watch so a change
    /// applies without a restart. The default one by default.
    fn idle_timeout(&self) -> BoxFuture<'_, Duration> {
        Box::pin(async { DEFAULT_SUPPORT_IDLE_TIMEOUT })
    }
}

/// The Runs that execute the Agents de support, one at a time per Actor,
/// implemented by the `run` side: each gesture writes what happened in the
/// Run's log, which its record follows before the gesture answers. None asks
/// an Operation: the caller did.
pub trait SupportRuns: Send + Sync {
    /// Whether an extension provides Runners: an agent may then run on a
    /// harness the daemon's machine lacks.
    fn runners_provided(&self) -> bool;

    /// Where the agent `opening` would run if `actor` opened it now; nothing
    /// is opened nor reserved.
    fn would_open<'a>(
        &'a self,
        actor: &'a Actor,
        opening: &'a SupportOpening,
    ) -> BoxFuture<'a, Result<SupportPlace, AssignmentRefusal>>;

    /// Open the Run of the agent of `actor`, known by `session`; its id. It
    /// may still be prepared on its Runner.
    fn open<'a>(
        &'a self,
        actor: &'a Actor,
        session: &'a str,
        opening: &'a SupportOpening,
    ) -> BoxFuture<'a, Result<String, NotOpened>>;

    /// Bring the Run `run_id`, set aside, back on a Runner, for `actor`, with
    /// the `question` its agent reads first.
    fn resume<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
        question: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>>;

    /// Set the Run `run_id` aside: its Runner keeps nothing of it, its
    /// conversation is kept. `Err` says why it is not (its agent is at work).
    fn set_aside<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Result<(), String>>;

    /// End the Run `run_id`, for `actor`; for the daemon itself without one.
    fn terminate<'a>(
        &'a self,
        run_id: &'a str,
        actor: Option<&'a Actor>,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>>;

    /// Where the Run `run_id` is, or is being prepared.
    fn place<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, SupportPlace>;
}

/// The time, as the idle watch reads it: the system's, or a test's.
pub trait SupportClock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

/// The system's clock.
pub struct SystemClock;

impl SupportClock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// The skills an Agent de support receives. Implemented by the composition
/// root over the Banque de skills.
pub trait SupportSkills: Send + Sync {
    /// Deliver the skills PDO manages (the core's and the extensions') into
    /// `dir`, replacing what an earlier opening left there; the names
    /// delivered.
    fn deliver<'a>(&'a self, dir: &'a Path) -> BoxFuture<'a, Result<Vec<String>, String>>;
}

/// The public repository of the core. Implemented by the composition root
/// over git.
pub trait CoreRepository: Send + Sync {
    /// Its address, for a clone made on another machine.
    fn url(&self) -> String;
    /// Whether the repository has the tag `tag`; `Err` when it could not be
    /// asked (no network, no git).
    fn has_tag<'a>(&'a self, tag: &'a str) -> BoxFuture<'a, Result<bool, String>>;
    /// Clone the repository at `tag`, one commit deep, into `dest`: complete,
    /// or nothing left there.
    fn clone_at<'a>(&'a self, tag: &'a str, dest: &'a Path) -> BoxFuture<'a, Result<(), String>>;
}
