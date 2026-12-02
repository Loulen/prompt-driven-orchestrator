//! The Défaut d'un Acteur of the caller (CONTEXT.md → *Défaut d'un Acteur*):
//! read and replaced for the Actor the daemon established for the request,
//! never another's — the same posture as its Apparence (ADR-0096). Only a
//! person keeps one (the Opérateur local, an Actor an extension identified):
//! an agent's node or a Trigger has no interface to choose it.

use pdo_kernel::Actor;
use tracing::error;

use crate::application::SettingsError;
use crate::domain::agent_default::ActorAgentDefault;
use crate::Settings;

impl Settings {
    /// `actor`'s Défaut, as stored: it may name a profile deleted since.
    pub async fn agent_default(&self, actor: &Actor) -> Result<ActorAgentDefault, SettingsError> {
        let profile_id = self.actor_defaults.get(actor).await.map_err(|e| {
            error!(
                "failed to read the agent default of a {}: {e}",
                actor.kind()
            );
            SettingsError::Storage(e.0)
        })?;
        Ok(ActorAgentDefault { profile_id })
    }

    /// Replace `actor`'s Défaut with `document`: a named profile of the
    /// instance, or none. Answers the document kept.
    pub async fn set_agent_default(
        &self,
        actor: &Actor,
        document: ActorAgentDefault,
    ) -> Result<ActorAgentDefault, SettingsError> {
        if !matches!(actor, Actor::LocalOperator | Actor::Identified { .. }) {
            return Err(SettingsError::Invalid(format!(
                "a {} has no agent default: only a person keeps one",
                actor.kind()
            )));
        }
        let profile_id = document
            .profile_id
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty());
        if let Some(id) = &profile_id {
            let known = self
                .profiles
                .get(id)
                .await
                .map_err(|e| SettingsError::Storage(e.0))?;
            if known.is_none() {
                return Err(SettingsError::Invalid(format!(
                    "no agent profile `{id}`: the default names one of the instance's profiles"
                )));
            }
        }
        self.actor_defaults
            .put(actor, profile_id.as_deref())
            .await
            .map_err(|e| {
                error!(
                    "failed to write the agent default of a {}: {e}",
                    actor.kind()
                );
                SettingsError::Storage(e.0)
            })?;
        Ok(ActorAgentDefault { profile_id })
    }
}
