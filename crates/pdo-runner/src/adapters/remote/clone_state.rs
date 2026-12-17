//! What the daemon asks a provided Runner of a Run's clone before an archive
//! deletes it (revision 8, the **Travail retenu**).

use super::RemoteRunner;
use crate::domain::contract::{CloneState, RunnerRequest, CLONE_STATE_REVISION};

impl RemoteRunner {
    /// [`ProvidedRunner::clone_state`](crate::application::registry::ProvidedRunner::clone_state):
    /// asked as a probe, waited on for its timeout at most. `Err` names why
    /// the Runner could not tell: lost, unreachable, silent, or a peer below
    /// revision 8.
    pub(super) fn clone_state_of(
        &self,
        run_id: &str,
        pushed: &[String],
    ) -> Result<CloneState, String> {
        let link = self.link().map_err(|e| format!("{e:#}"))?;
        let revision = {
            let state = self.state();
            let current = state
                .link
                .as_ref()
                .is_some_and(|l| std::sync::Arc::ptr_eq(l, &link));
            if !current {
                return Err(format!(
                    "the link to the Runner `{}` closed while it opened",
                    self.name
                ));
            }
            state.revision
        };
        if revision < CLONE_STATE_REVISION {
            return Err(format!(
                "the Runner `{}` speaks revision {revision}, which does not tell the state of its \
                 clone (revision {CLONE_STATE_REVISION})",
                self.name
            ));
        }
        let asked = self.exchange_on(
            &link,
            RunnerRequest::CloneState {
                run_id: run_id.to_string(),
                pushed: pushed.to_vec(),
            },
            self.wiring.timeouts.probe,
        );
        asked
            .and_then(|v| Ok(serde_json::from_value::<CloneState>(v)?))
            .map_err(|e| self.as_shown(&format!("{e:#}")))
    }
}
