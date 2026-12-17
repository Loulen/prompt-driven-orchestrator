//! Remove the page mounts of a Run being archived. Called by the `run` context,
//! which holds [`PageMountLock`] for the whole archive so no agent of that Run
//! mounts a page meanwhile. A consequence of the archive, not an Operation of
//! its own.

use std::sync::Arc;

use tokio::sync::MutexGuard;

use super::page_journal::PageMountLock;
use super::ports::{PageFiles, PageMountRepository, StorageError};

pub struct ReleaseRunPages {
    pages: Arc<dyn PageMountRepository>,
    files: Arc<dyn PageFiles>,
    lock: PageMountLock,
}

impl ReleaseRunPages {
    pub fn new(
        pages: Arc<dyn PageMountRepository>,
        files: Arc<dyn PageFiles>,
        lock: PageMountLock,
    ) -> Self {
        Self { pages, files, lock }
    }

    /// Hold every page-mount mutation off until the guard drops.
    pub async fn hold(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().await
    }

    /// [`Self::hold`], with a guard that owns its share of the lock.
    pub async fn hold_owned(&self) -> tokio::sync::OwnedMutexGuard<()> {
        self.lock.lock_owned().await
    }

    /// Remove the mounts `run_id` made, and the copies of the pages it sent;
    /// how many went.
    pub async fn execute(&self, run_id: &str) -> Result<u64, StorageError> {
        let directories: Vec<String> = self
            .pages
            .list()
            .await?
            .into_iter()
            .filter(|mount| mount.run_id.as_deref() == Some(run_id))
            .filter_map(|mount| mount.directory().map(str::to_string))
            .collect();
        let removed = self.pages.remove_for_run(run_id).await?;
        for directory in directories {
            self.files.discard_sent(std::path::Path::new(&directory));
        }
        Ok(removed)
    }
}
