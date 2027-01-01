//! Read the Agent de support of an Actor.

use pdo_harness::domain::agent_choice::AgentChoice;
use pdo_kernel::Actor;

use super::ports::SupportPlace;
use super::Support;
use crate::domain::names::support_session_name_of;
use crate::domain::support::SupportAgent;
use crate::domain::support_idle::rfc3339;

/// The Agent de support of an Actor, as the interface and the CLI read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportStatus {
    /// Its session's name, live or not: the same for each agent of the Actor.
    pub session: String,
    /// Whether it is open, whatever its phase.
    pub alive: bool,
    /// Where it is, while it is open.
    pub phase: Option<SupportPhase>,
    /// The Run that executes it, while it is open.
    pub run_id: Option<String>,
    /// The name its terminal is opened by, while it is open.
    pub terminal: Option<String>,
    /// The Runner it is on, or is prepared on, by its name; `None` on the
    /// machine of the daemon.
    pub runner: Option<String>,
    /// Whether an agent may run on a Runner an extension provides, whatever
    /// harnesses this machine has.
    pub runners_provided: bool,
    /// What its person is told while it is set aside.
    pub set_aside: Option<SupportAside>,
    /// The agent it runs, while it is open.
    pub agent: Option<SupportAgent>,
    /// The choice the Actor last opened one with: the next opening proposes
    /// it.
    pub last_choice: Option<AgentChoice>,
    /// The last question the Actor gave one, at its opening or later.
    pub last_question: Option<String>,
    /// Its person's last input (RFC 3339), while it lives and the daemon
    /// watches it.
    pub last_input_at: Option<String>,
    /// When it last wrote in its terminal (RFC 3339), while it lives.
    pub last_output_at: Option<String>,
    /// « Still there? », while it is asked.
    pub still_there: Option<StillThere>,
}

/// Where an open Agent de support is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupportPhase {
    /// Its Runner prepares it: its agent did not start.
    Preparing,
    /// It answers.
    Ready,
    /// It gave its session back, and keeps its conversation.
    SetAside,
}

/// An Agent de support set aside.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SupportAside {
    /// The seconds without a question it was set aside after; `None` when
    /// something else set it aside (its Runner drained).
    pub idle_secs: Option<u32>,
    /// Whether it is resuming: a question or « Resume » was given.
    pub resuming: bool,
    /// Why its last resume was refused.
    pub refusal: Option<String>,
}

/// « Still there? », asked: when the agent closes without an answer, and
/// after how long without input it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StillThere {
    /// RFC 3339.
    pub closes_at: String,
    /// The seconds left now: what a countdown reads, whatever its clock says.
    pub closes_in_secs: u32,
    pub idle_timeout_secs: u32,
}

impl Support {
    /// The agent of `actor`. A read of its own: no Operation.
    pub async fn status(&self, actor: &Actor) -> SupportStatus {
        let session = support_session_name_of(actor);
        let live = self.live(&session);
        let record = self.record(&session);
        let mut status = SupportStatus {
            alive: live.is_some(),
            phase: None,
            run_id: None,
            terminal: None,
            runner: None,
            runners_provided: self.sessions.runs.runners_provided(),
            set_aside: None,
            agent: record.agent.filter(|_| live.is_some()),
            last_choice: record.last_choice,
            last_question: record.last_question,
            session,
            last_input_at: None,
            last_output_at: None,
            still_there: None,
        };
        let Some(live) = live else {
            return status;
        };
        status.phase = Some(if live.is_preparing() {
            SupportPhase::Preparing
        } else if live.is_set_aside() {
            SupportPhase::SetAside
        } else {
            SupportPhase::Ready
        });
        status.runner = match self.sessions.runs.place(&live.run_id).await {
            SupportPlace::On(name) => Some(name),
            SupportPlace::Here => None,
        };
        status.set_aside = live.record.session.set_aside.as_ref().map(|aside| {
            use pdo_extension_api::HostedAsidePhase;
            SupportAside {
                idle_secs: record.aside_after_secs,
                resuming: aside.phase != HostedAsidePhase::SetAside,
                refusal: aside.refusal.clone(),
            }
        });
        let now = self.clock.now();
        if let Some(watched) = self.watched().get(&status.session) {
            let idleness = &watched.idleness;
            status.last_input_at = Some(rfc3339(idleness.last_input));
            status.still_there = idleness.closes_at().zip(watched.asked_after_secs).map(
                |(closes_at, idle_timeout_secs)| StillThere {
                    closes_at: rfc3339(closes_at),
                    closes_in_secs: idleness.closes_in_secs(now).unwrap_or(0),
                    idle_timeout_secs,
                },
            );
        }
        let output = self.sessions.tmux.last_output_at(&live.terminal);
        status.last_output_at = output.map(|at| rfc3339(at.into()));
        status.run_id = Some(live.run_id);
        status.terminal = Some(live.terminal);
        status
    }
}
