//! Unmount a page (`pdo page unmount`, `DELETE /pages/{name}`).

use std::sync::Arc;

use pdo_kernel::authorization::{authorize, granted, Denied};
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};

use super::enter_port_mount::MountSessions;
use super::page_journal::{journal, PageMountLock, SessionClaim};
use super::place_page_mount::PlacePageMount;
use super::ports::{PageFiles, PageMountRepository, Runs, StorageError};
use super::record_audit::RecordAudit;
use crate::domain::audit::ActorHint;
use crate::domain::page_mount::PageMount;

/// Why the page was not unmounted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnmountPageError {
    Refused(Denied),
    SessionRefused(String),
    NotFound(String),
    Storage(StorageError),
    /// The Run's event log refused the journal line; the mount was restored.
    Journal(String),
}

pub struct UnmountPage {
    pages: Arc<dyn PageMountRepository>,
    files: Arc<dyn PageFiles>,
    runs: Arc<dyn Runs>,
    audit: RecordAudit,
    host: Arc<dyn ExtensionHost>,
    lock: PageMountLock,
    place: Arc<PlacePageMount>,
    /// The sessions of the mounts de port: an unmounted one's are forgotten.
    sessions: Arc<MountSessions>,
}

impl UnmountPage {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        pages: Arc<dyn PageMountRepository>,
        files: Arc<dyn PageFiles>,
        runs: Arc<dyn Runs>,
        audit: RecordAudit,
        host: Arc<dyn ExtensionHost>,
        lock: PageMountLock,
        place: Arc<PlacePageMount>,
        sessions: Arc<MountSessions>,
    ) -> Self {
        Self {
            pages,
            files,
            runs,
            audit,
            host,
            lock,
            place,
            sessions,
        }
    }

    /// Unmount `name` for `actor`: its owner may; anyone else is judged
    /// `page_mount` × `delete` in the Projet of the mount (none for a mount
    /// outside any Projet).
    pub async fn execute(
        &self,
        actor: &Actor,
        name: &str,
        hint: ActorHint,
    ) -> Result<PageMount, UnmountPageError> {
        // Under the lock: the mount judged is the one removed, never a
        // namesake remounted by another Run in between.
        let _guard = self.lock.lock().await;
        let operation = Operation::new(ResourceKind::PageMount, Verb::Delete).on(name);
        let operation = self.place.execute(actor, operation).await;
        if self.place.owned_by(actor, &operation).await {
            granted(actor, &operation);
        } else {
            authorize(self.host.as_ref(), actor, &operation).map_err(UnmountPageError::Refused)?;
        }
        let session = SessionClaim::of(actor);
        if let Some(claim) = &session {
            self.runs
                .verify(&claim.run_id, &claim.node_id)
                .await
                .map_err(UnmountPageError::SessionRefused)?;
        }

        let mount = match self.pages.remove(name).await {
            Ok(Some(mount)) => mount,
            Ok(None) => return Err(UnmountPageError::NotFound(name.to_string())),
            Err(e) => return Err(UnmountPageError::Storage(e)),
        };

        if let Err(error) = journal(
            &self.runs,
            &self.audit,
            session.as_ref(),
            hint,
            "page_mount.unmounted",
            Some(serde_json::json!(mount)),
            None,
        )
        .await
        {
            if let Err(restore) = self.pages.insert(&mount).await {
                tracing::error!(
                    "failed to restore page mount {} after event error: {restore}",
                    mount.name
                );
            }
            return Err(UnmountPageError::Journal(error));
        }
        // Nobody enters an unmounted app any more, not even with a cookie.
        self.sessions.forget(&mount.name);
        // The copy of a page sent with its mount goes with it.
        if let Some(directory) = mount.directory() {
            self.files.discard_sent(std::path::Path::new(directory));
        }
        Ok(mount)
    }
}
