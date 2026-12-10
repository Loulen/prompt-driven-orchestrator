//! The Runs the daemon tells a provided Runner it entrusts to it (ADR-0136,
//! the *Ménage de fin de Run*).

use super::RemoteRunner;

impl RemoteRunner {
    /// Tell the Runner the Runs it is entrusted (ADR-0136), on its open link
    /// at revision 6 only, never once it is lost.
    pub(super) fn send_entrusted(&self, runs: &[crate::domain::end_of_run::EntrustedRun]) {
        let link = {
            let state = self.state();
            if state.lost.is_some()
                || state.revision < crate::domain::contract::ENTRUSTED_RUNS_REVISION
            {
                return;
            }
            let Some(link) = state.link.clone() else {
                return;
            };
            link
        };
        let ended = runs
            .iter()
            .filter(|r| r.state == crate::domain::end_of_run::EntrustedState::Ended)
            .count();
        tracing::info!(
            "runner `{}`: told the {} Run(s) it is entrusted ({ended} ended)",
            self.name,
            runs.len()
        );
        self.notify(
            &link,
            crate::domain::contract::RunnerRequest::EntrustedRuns {
                runs: runs.to_vec(),
            },
        );
    }
}
