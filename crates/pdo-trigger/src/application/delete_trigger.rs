//! Delete a Trigger (`DELETE /triggers/{id}`): `trigger` × `delete`. Its fire
//! history stays, so the stats keep counting its fires.

use pdo_kernel::{Actor, Verb};
use pdo_platform::domain::audit::ActorHint;
use tracing::error;

use super::{operation, TriggerError};
use crate::Triggers;

impl Triggers {
    pub async fn delete(
        &self,
        actor: &Actor,
        hint: ActorHint,
        id: &str,
    ) -> Result<(), TriggerError> {
        // The loaded row is the "before" snapshot, read before it is gone:
        // `delete` returns `bool`, never the row, so a later read would leave the
        // audit a dead UUID.
        let (before, delete) = self
            .load_authorized(actor, Verb::Delete, id, "trigger not found")
            .await?;
        match self.store.delete(id).await {
            Ok(true) => {
                // Read in the Projets it was in: gone, it is in none.
                let read = operation(Verb::Read, Some(id)).in_projects(delete.projects.clone());
                self.announce_about(
                    serde_json::json!({
                        "type": "trigger_deleted",
                        "trigger_id": id,
                    }),
                    &read,
                );
                self.journal(
                    hint,
                    "trigger.deleted",
                    ("trigger", Some(id)),
                    serde_json::to_value(&before).ok(),
                    None,
                )
                .await;
                Ok(())
            }
            // Deleted meanwhile by another request.
            Ok(false) => Err(TriggerError::NotFound("trigger not found".to_string())),
            Err(e) => {
                error!("failed to delete trigger: {e}");
                Err(TriggerError::Storage(
                    "failed to delete trigger".to_string(),
                ))
            }
        }
    }
}
