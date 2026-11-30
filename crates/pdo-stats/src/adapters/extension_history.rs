//! The stats context, as what reads the history of the Runs for the
//! extensions' `Host` (MT-3, the kernel's [`RunHistory`] port). Weak: the
//! extensions must not keep the context alive past the daemon.

use std::sync::{Arc, Weak};

use pdo_extension_api::{
    Actor, HistoryUnread, RunEventsRead, RunPeriod, RunSteeringRead, RunsRead,
};
use pdo_kernel::extension_host::RunHistory;

use crate::Stats;

pub struct ExtensionHistory(Weak<Stats>);

impl ExtensionHistory {
    pub fn of(stats: &Arc<Stats>) -> Self {
        Self(Arc::downgrade(stats))
    }
}

fn stopping() -> HistoryUnread {
    HistoryUnread::unavailable("the daemon is stopping")
}

impl RunHistory for ExtensionHistory {
    fn runs(&self, actor: &Actor, period: RunPeriod) -> RunsRead {
        let stats = self.0.upgrade();
        let actor = actor.clone();
        Box::pin(async move {
            let stats = stats.ok_or_else(stopping)?;
            stats.read_history().runs(&actor, &period).await
        })
    }

    fn run_events(&self, actor: &Actor, run_id: &str) -> RunEventsRead {
        let stats = self.0.upgrade();
        let (actor, run_id) = (actor.clone(), run_id.to_string());
        Box::pin(async move {
            let stats = stats.ok_or_else(stopping)?;
            stats.read_history().events(&actor, &run_id).await
        })
    }

    fn run_steering(&self, actor: &Actor, run_id: &str) -> RunSteeringRead {
        let stats = self.0.upgrade();
        let (actor, run_id) = (actor.clone(), run_id.to_string());
        Box::pin(async move {
            let stats = stats.ok_or_else(stopping)?;
            stats.read_history().steering(&actor, &run_id).await
        })
    }
}
