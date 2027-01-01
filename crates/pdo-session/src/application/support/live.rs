//! The Run that executes the Agent de support of an Actor now.

use pdo_extension_api::{HostedAsidePhase, HostedState};

use super::Support;
use crate::domain::hosted::HostedRecord;
use crate::domain::support::SUPPORT_OPENER;

/// The live agent of an Actor: the session of its Run.
#[derive(Debug, Clone)]
pub(super) struct Live {
    pub(super) run_id: String,
    /// The name of its tmux session, what its terminal is known by.
    pub(super) terminal: String,
    pub(super) record: HostedRecord,
}

impl Live {
    fn of(record: HostedRecord) -> Option<Self> {
        Some(Self {
            run_id: record.run.as_ref()?.run_id.clone(),
            terminal: record.id().to_string(),
            record,
        })
    }

    /// Whether its agent did not start yet: its Runner prepares it.
    pub(super) fn is_preparing(&self) -> bool {
        self.record.session.state == HostedState::Starting
    }

    pub(super) fn is_set_aside(&self) -> bool {
        self.record.is_set_aside()
    }

    /// Whether it resumes, a question kept for it to read first.
    pub(super) fn resumes_with_a_question(&self) -> bool {
        let aside = self.record.session.set_aside.as_ref();
        aside.is_some_and(|aside| aside.answered && aside.phase != HostedAsidePhase::SetAside)
    }

    /// Why its last resume was refused, while it is set aside since.
    pub(super) fn resume_refusal(&self) -> Option<String> {
        self.record.session.set_aside.as_ref()?.refusal.clone()
    }

    /// Whether its agent waits for its person.
    pub(super) fn awaits(&self) -> bool {
        self.record.session.state == HostedState::AwaitingUser && !self.is_set_aside()
    }
}

/// Every Agent de support recorded, live or ended, in the order they were
/// opened.
fn recorded(support: &Support) -> impl Iterator<Item = HostedRecord> {
    let all = support.sessions.records.all();
    all.into_iter()
        .filter(|record| record.session.extension == SUPPORT_OPENER)
}

impl Support {
    /// The live agent known by `session`, the last one opened.
    pub(super) fn live(&self, session: &str) -> Option<Live> {
        recorded(self)
            .filter(|record| record.session.key == session && record.is_live())
            .last()
            .and_then(Live::of)
    }

    /// Every live agent, by session.
    pub(super) fn all_live(&self) -> Vec<(String, Live)> {
        recorded(self)
            .filter(HostedRecord::is_live)
            .filter_map(|record| Some((record.session.key.clone(), Live::of(record)?)))
            .collect()
    }

    /// The Runs of the agents known by `session` that are not over for good:
    /// the live ones, and the last one when its process went on its own, which
    /// may come back with a Runner thought lost.
    pub(super) fn not_closed(&self, session: &str) -> Vec<String> {
        use pdo_extension_api::EndReason;
        let all: Vec<HostedRecord> = recorded(self)
            .filter(|record| record.session.key == session)
            .collect();
        let last = all.len().saturating_sub(1);
        all.into_iter()
            .enumerate()
            .filter(|(at, record)| {
                let exited = record.session.end_reason == Some(EndReason::Exited);
                record.is_live() || (*at == last && exited)
            })
            .filter_map(|(_, record)| Some(record.run?.run_id))
            .collect()
    }

    /// The Agent de support whose terminal is `terminal`, by its session;
    /// `None` for any other session's.
    pub(super) fn session_of_terminal(&self, terminal: &str) -> Option<String> {
        let record = self.sessions.records.by_id(terminal)?;
        record.target().is_support().then_some(record.session.key)
    }
}
