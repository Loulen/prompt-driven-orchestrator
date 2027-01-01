//! The Run of an Agent de support, as the session context drives it.

use std::sync::Arc;

use pdo_extension_api::SetAsideRequest;
use pdo_kernel::Actor;
use pdo_session::domain::support_run::{NotOpened, SupportOpening, SupportPlace};
use tracing::warn;

use super::gestures::last_word;
use crate::application::events::reload_run_state;
use crate::Runs;

impl Runs {
    /// Open the Agent de support of `actor`, known by `session`: the id of its
    /// Run. One whose agent could not start leaves nothing.
    pub async fn open_support(
        self: &Arc<Self>,
        actor: &Actor,
        session: &str,
        opening: &SupportOpening,
    ) -> Result<String, NotOpened> {
        let run_id = self.create_support_run(actor, session, opening).await?;
        let why = match self.session_runs.record(&run_id) {
            Some(record) if record.is_live() => return Ok(run_id),
            Some(record) => last_word(&record),
            None => "its log could not be read".into(),
        };
        if let Err(kept) = self.forget_session(&run_id).await {
            warn!("run {run_id}: its support agent did not start, and it stays: {kept:?}");
        }
        Err(NotOpened::Failed(why))
    }

    /// Set the Run `run_id` of an idle Agent de support aside, or say why it
    /// is not.
    pub async fn set_support_aside(self: &Arc<Self>, run_id: &str) -> Result<(), String> {
        let asked = Box::pin(self.set_aside(&SetAsideRequest::new(run_id))).await;
        asked.map(drop).map_err(|refusal| refusal.reason)
    }

    /// Where the Run `run_id` is, or is being prepared.
    pub async fn place_of_support(&self, run_id: &str) -> SupportPlace {
        if let Some(runner) = self.runners().runner_of(run_id) {
            return SupportPlace::On(self.runners().name_of(&runner));
        }
        let state = reload_run_state(self, run_id).await.map(|(_, state)| state);
        let Some(affectation) = state.map(|state| state.affectation) else {
            return SupportPlace::Here;
        };
        match affectation.preparation {
            Some(preparation) => SupportPlace::On(preparation.runner_name),
            None => affectation
                .runner_name
                .map_or(SupportPlace::Here, SupportPlace::On),
        }
    }
}
