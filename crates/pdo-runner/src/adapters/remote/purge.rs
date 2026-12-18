//! The *Purge des caches* of a Run's clone on a provided Runner (protocol 3).

use super::RemoteRunner;
use crate::application::RunnerPurge;
use crate::domain::contract::{carries_disk, PurgeReport, RunnerRequest};

impl RemoteRunner {
    /// [`ProvidedRunner::purge_caches`](crate::application::registry::ProvidedRunner::purge_caches).
    pub(super) fn purge_caches_of(&self, run_id: &str) -> RunnerPurge {
        let not_done = |reason: String| RunnerPurge::not_done(&self.name, reason);
        // Opening the link (if it is down) tells which version it speaks.
        let protocol = match self.link() {
            Ok(link) => match self.protocol_of(&link) {
                Some(protocol) => protocol,
                None => return not_done("the link to the Runner closed while it opened".into()),
            },
            Err(e) => return not_done(format!("{e:#}")),
        };
        if !carries_disk(protocol) {
            return not_done(format!(
                "the Runner `{}` speaks protocol {protocol}, which has no purge of the caches",
                self.name
            ));
        }
        let asked = self.request(
            RunnerRequest::PurgeCaches {
                run_id: run_id.to_string(),
            },
            self.wiring.timeouts.long,
        );
        match asked.and_then(|v| Ok(serde_json::from_value::<PurgeReport>(v)?)) {
            Ok(report) => RunnerPurge::done(&self.name, report),
            Err(e) => not_done(self.as_shown(&format!("{e:#}"))),
        }
    }
}
