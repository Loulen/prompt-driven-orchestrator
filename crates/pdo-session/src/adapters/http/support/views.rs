//! What `/sessions/support*` says and reads: the caller's Agent de support, and
//! the bodies of the gestures on it.

use pdo_harness::domain::agent_choice::AgentChoice;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::application::support::{StillThere, SupportAside, SupportPhase, SupportStatus};
use crate::domain::support::SupportAgent;

/// The agent an Agent de support runs.
#[derive(Serialize, TS)]
#[ts(export)]
pub struct SupportAgentView {
    pub choice: AgentChoice,
    /// The profile's name, or `Custom`.
    pub label: String,
    pub harness: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// RFC 3339.
    pub opened_at: String,
}

impl From<SupportAgent> for SupportAgentView {
    fn from(agent: SupportAgent) -> Self {
        Self {
            choice: agent.choice,
            label: agent.label,
            harness: agent.harness,
            model: agent.model,
            effort: agent.effort,
            opened_at: agent.opened_at,
        }
    }
}

/// `GET /sessions/support`, and the answer of every gesture: the caller's
/// Agent de support.
#[derive(Serialize, TS)]
#[ts(export)]
pub struct SupportStatusResponse {
    /// Its session's name, live or not: the same for each agent of the caller.
    pub session: String,
    /// Whether it is open, whatever its phase.
    pub alive: bool,
    /// Where it is, while it is open.
    pub phase: Option<SupportPhaseView>,
    /// The Run that executes it, while it is open.
    pub run_id: Option<String>,
    /// The session its terminal is opened by (`/sessions/<terminal>/pty`),
    /// while it is open.
    pub terminal: Option<String>,
    /// The Runner it is on, or is prepared on, by its name; null on the
    /// machine of the daemon.
    pub runner: Option<String>,
    /// Whether an extension provides Runners: an agent may then be opened on a
    /// harness the daemon's machine lacks.
    pub runners_provided: bool,
    /// What to say of it while it is set aside.
    pub set_aside: Option<SupportAsideView>,
    /// The agent it runs, while it is open.
    pub agent: Option<SupportAgentView>,
    /// The choice the caller last opened one with.
    pub last_choice: Option<AgentChoice>,
    /// The last question the caller gave one, at its opening or later.
    pub last_question: Option<String>,
    /// The caller's last input into it (RFC 3339), while it lives.
    pub last_input_at: Option<String>,
    /// When it last wrote in its terminal (RFC 3339), while it lives: a new
    /// answer for a tab that does not show it.
    pub last_output_at: Option<String>,
    /// « Still there? », while it is asked.
    pub still_there: Option<StillThereView>,
}

/// Where an open Agent de support is.
#[derive(Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SupportPhaseView {
    /// Its Runner prepares it: its agent did not start.
    Preparing,
    /// It answers.
    Ready,
    /// It gave its session back, and keeps its conversation.
    SetAside,
}

impl From<SupportPhase> for SupportPhaseView {
    fn from(phase: SupportPhase) -> Self {
        match phase {
            SupportPhase::Preparing => Self::Preparing,
            SupportPhase::Ready => Self::Ready,
            SupportPhase::SetAside => Self::SetAside,
        }
    }
}

/// An Agent de support set aside.
#[derive(Serialize, TS)]
#[ts(export)]
pub struct SupportAsideView {
    /// The seconds without a question it was set aside after; null when
    /// something else set it aside.
    pub idle_secs: Option<u32>,
    /// Whether it is resuming: a question or « Resume » was given.
    pub resuming: bool,
    /// Why its last resume was refused.
    pub refusal: Option<String>,
}

impl From<SupportAside> for SupportAsideView {
    fn from(aside: SupportAside) -> Self {
        Self {
            idle_secs: aside.idle_secs,
            resuming: aside.resuming,
            refusal: aside.refusal,
        }
    }
}

/// « Still there? », asked: the agent closes at `closes_at` without an
/// answer.
#[derive(Serialize, TS)]
#[ts(export)]
pub struct StillThereView {
    /// RFC 3339.
    pub closes_at: String,
    /// The seconds left now: what a countdown reads, whatever its clock says.
    pub closes_in_secs: u32,
    /// The idle timeout it was asked after.
    pub idle_timeout_secs: u32,
}

impl From<StillThere> for StillThereView {
    fn from(still: StillThere) -> Self {
        Self {
            closes_at: still.closes_at,
            closes_in_secs: still.closes_in_secs,
            idle_timeout_secs: still.idle_timeout_secs,
        }
    }
}

impl From<SupportStatus> for SupportStatusResponse {
    fn from(status: SupportStatus) -> Self {
        Self {
            session: status.session,
            alive: status.alive,
            phase: status.phase.map(Into::into),
            run_id: status.run_id,
            terminal: status.terminal,
            runner: status.runner,
            runners_provided: status.runners_provided,
            set_aside: status.set_aside.map(Into::into),
            agent: status.agent.map(Into::into),
            last_choice: status.last_choice,
            last_question: status.last_question,
            last_input_at: status.last_input_at,
            last_output_at: status.last_output_at,
            still_there: status.still_there.map(Into::into),
        }
    }
}

/// Body of `POST /sessions/support`.
#[derive(Deserialize, TS)]
#[ts(export)]
pub struct OpenSupportRequest {
    /// A profile or a custom combination; `inherit` is refused.
    pub choice: AgentChoice,
    /// The first question; none opens the agent waiting for one.
    #[serde(default)]
    #[ts(optional)]
    pub question: Option<String>,
    /// Close the agent open now, if any, and open this one.
    #[serde(default)]
    #[ts(optional)]
    pub replace: Option<bool>,
}

/// Body of `POST /sessions/support/check`.
#[derive(Deserialize, TS)]
#[ts(export)]
pub struct CheckSupportRequest {
    /// The agent the caller would open.
    pub choice: AgentChoice,
}

/// `POST /sessions/support/check`: whether an agent on this choice would open
/// now.
#[derive(Serialize, TS)]
#[ts(export)]
pub struct CheckSupportResponse {
    /// The Runner it would be on, by its name; null on the machine of the
    /// daemon, and when it would not open.
    pub runner: Option<String>,
    /// Why it would not open; null when it would.
    pub refusal: Option<SupportRefusalView>,
}

/// Why an Agent de support does not open.
#[derive(Serialize, TS)]
#[ts(export)]
pub struct SupportRefusalView {
    /// `harness_not_carried` when another harness may open; else why no Runner
    /// takes it, or why the choice names no agent.
    pub code: String,
    /// The harness asked for, when the choice names one.
    pub harness: Option<String>,
    /// Why, for a person.
    pub reason: String,
    /// What to do about it, if anything can be done.
    pub remedy: Option<String>,
}

/// Body of `POST /sessions/support/source`, which an older command line sends
/// empty.
#[derive(Deserialize, Default, TS)]
#[ts(export)]
pub struct CoreSourceRequest {
    /// The caller can clone on its own machine.
    #[serde(default)]
    pub clones: bool,
}

/// `POST /sessions/support/source`: the core at the instance's tag.
#[derive(Serialize, TS)]
#[ts(export)]
pub struct CoreSourceResponse {
    /// The tag of the core this instance is built on (`v2.80.4`).
    pub tag: String,
    /// The folder of the clone, on the daemon's machine; null when the agent
    /// runs on another one.
    pub path: Option<String>,
    /// The repository to clone at `tag` on the agent's machine, when it is not
    /// the daemon's.
    pub repository: Option<String>,
}

/// Body of `POST /sessions/support/ask`.
#[derive(Deserialize, TS)]
#[ts(export)]
pub struct AskSupportRequest {
    pub question: String,
}
