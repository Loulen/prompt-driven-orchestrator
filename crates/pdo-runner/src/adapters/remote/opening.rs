//! The opening of the link to a provided Runner: the handshake that settles
//! the version, the revision and the Instance that answers (ADR-0133).

use std::sync::Arc;
use std::time::Instant;

use anyhow::bail;
use pdo_extension_api::FrameLink;
use tracing::info;

use super::inbound::Inbound;
use super::RemoteRunner;
use crate::application::RunnerUnreachable;
use crate::domain::contract::{
    Hello, RunnerRequest, Welcome, OLDEST_PROTOCOL, SESSIONS_DECLARED_REVISION,
};

impl RemoteRunner {
    /// The open link, opened (and handshaken) when there is none.
    pub(super) fn link(&self) -> anyhow::Result<Arc<dyn FrameLink>> {
        if let Some(lost) = &self.state().lost {
            bail!(RunnerUnreachable(format!(
                "the Runner `{}` was declared lost: {lost}",
                self.name
            )));
        }
        if let Some(link) = self.state().link.clone() {
            return Ok(link);
        }
        let _opening = self.opening.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(link) = self.state().link.clone() {
            return Ok(link);
        }
        // A stream of a former link would send on this one: none survives it.
        self.close_port_streams();
        let generation = {
            let mut state = self.state();
            state.generation += 1;
            state.probes.opening();
            // The opening speaks the oldest version: any spoken peer reads it.
            state.protocol = OLDEST_PROTOCOL;
            state.revision = 0;
            state.generation
        };
        let inbound = Arc::new(Inbound {
            runner: self.me.clone(),
            generation,
        });
        let link: Arc<dyn FrameLink> = Arc::from(
            self.wiring
                .provider
                .open_link(&self.id, inbound)
                .map_err(|e| {
                    RunnerUnreachable(format!("cannot reach the Runner `{}`: {e}", self.name))
                })?,
        );
        let hello = Hello::current();
        let welcome = self.exchange_on(
            &link,
            RunnerRequest::Hello(hello.clone()),
            self.wiring.timeouts.command,
        );
        let welcome: Welcome = match welcome.and_then(|v| Ok(serde_json::from_value(v)?)) {
            Ok(w) => w,
            Err(e) => {
                link.close();
                bail!(RunnerUnreachable(format!(
                    "the Runner `{}` did not open the link: {e:#}",
                    self.name
                )));
            }
        };
        if !hello.protocols.contains(&welcome.protocol) {
            link.close();
            bail!(
                "the Runner `{}` speaks protocol {}, this daemon {:?}",
                self.name,
                welcome.protocol,
                hello.protocols
            );
        }
        let (name, w) = (&self.name, &welcome);
        info!(
            "runner link open: `{name}` ({}, Instance {}) speaks protocol {} revision {}, {:?} session(s) a previous process left stopped",
            w.runner,
            w.instance.as_deref().unwrap_or("unsaid"),
            w.protocol,
            w.revision,
            w.inherited_sessions_stopped
        );
        {
            let mut state = self.state();
            if state.closed_generation == generation {
                bail!(RunnerUnreachable(format!(
                    "the link to the Runner `{}` closed while it opened",
                    self.name
                )));
            }
            state.link = Some(link.clone());
            state.own_name = Some(welcome.runner.clone());
            state.protocol = welcome.protocol;
            state.revision = welcome.revision;
            state.instance = welcome.instance.clone();
            // With the link, before any sweep reads it: what the Runner
            // declares live is not dead for want of a report (CORE-737).
            let declared = welcome.sessions.iter().map(|s| s.session.as_str());
            let declares = welcome.revision >= SESSIONS_DECLARED_REVISION;
            let declared = declared.filter(|_| declares);
            state.probes.opened(Instant::now(), declared);
            // A new link declares them anew; an event of this opening came
            // after the Welcome was built, and is newer.
            if state.harnesses_heard != generation {
                state.harnesses = welcome.harnesses.clone().filter(|_| {
                    welcome.revision >= crate::domain::contract::HARNESS_VERSIONS_REVISION
                });
            }
        }
        // What still runs there: the decision side reattaches or stops it.
        // Only from a peer that negotiated it (revision 5). From revision 6,
        // even empty: the decision side then tells it the Runs it entrusts
        // (ADR-0136).
        if welcome.revision >= SESSIONS_DECLARED_REVISION {
            let always = welcome.revision >= crate::domain::contract::ENTRUSTED_RUNS_REVISION;
            self.hand_declared(welcome.sessions, always);
        }
        // What the Runner still holds unacknowledged comes again.
        self.notify(&link, RunnerRequest::ResendUnacknowledged);
        if welcome.revision >= crate::domain::contract::TRANSCRIPT_RELAY_REVISION {
            self.tell_mirror_lengths(&link);
        }
        Ok(link)
    }
}
