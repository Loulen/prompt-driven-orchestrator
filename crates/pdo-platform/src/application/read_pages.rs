//! Read the page mounts: the list, one mount, one file beneath a mount. Each
//! read is the Opération `page_mount` × `read` on the mount, in its Projet:
//! the list holds only the mounts the reader may read, a refused mount is not
//! served, and a concealed refusal reads as an unknown mount (ADR-0105).

use std::path::Path;
use std::sync::Arc;

use pdo_kernel::authorization::{authorize_entity_read, Denied, EntityRead};
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};

use super::ports::{PageFile, PageFiles, PageMountRepository, StorageError};
use crate::domain::page_mount::{requested_components, PageMount};

/// Why a mount was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadPageError {
    /// The reader may not read it.
    Refused(Denied),
    Storage(StorageError),
}

impl From<StorageError> for ReadPageError {
    fn from(error: StorageError) -> Self {
        ReadPageError::Storage(error)
    }
}

pub struct ReadPages {
    pages: Arc<dyn PageMountRepository>,
    files: Arc<dyn PageFiles>,
    host: Arc<dyn ExtensionHost>,
}

impl ReadPages {
    pub fn new(
        pages: Arc<dyn PageMountRepository>,
        files: Arc<dyn PageFiles>,
        host: Arc<dyn ExtensionHost>,
    ) -> Self {
        Self { pages, files, host }
    }

    /// The mounts `actor` may read, by name.
    pub async fn list(&self, actor: &Actor) -> Result<Vec<PageMount>, StorageError> {
        let mut mounts = self.pages.list().await?;
        mounts.retain(|mount| self.judge(actor, mount) == Ok(EntityRead::Shown));
        Ok(mounts)
    }

    /// The mount `name`, for `actor`: `Ok(None)` for an unknown one, and for
    /// one whose read is refused concealed, so that both answer alike.
    pub async fn get(&self, actor: &Actor, name: &str) -> Result<Option<PageMount>, ReadPageError> {
        let Some(mount) = self.pages.get(name).await? else {
            return Ok(None);
        };
        match self.judge(actor, &mount).map_err(ReadPageError::Refused)? {
            EntityRead::Shown => Ok(Some(mount)),
            EntityRead::AsUnknown => Ok(None),
        }
    }

    /// The file `path` names under the mount `name`, for `actor`. `Ok(None)`
    /// for an unknown mount (a concealed one included), a mount de port
    /// (served at its own origin), a path leaving the mount, or no such
    /// file — all a 404.
    ///
    /// A file missing from a directory the mount no longer serves (replaced,
    /// its copy sent discarded, between the two reads) is read again from
    /// the one it serves now: a replace never answers 404.
    pub async fn file(
        &self,
        actor: &Actor,
        name: &str,
        path: &str,
    ) -> Result<Option<PageFile>, ReadPageError> {
        let Some(directory) = self.directory(actor, name).await? else {
            return Ok(None);
        };
        let Some(components) = requested_components(path) else {
            return Ok(None);
        };
        if let Some(file) = self.files.read(Path::new(&directory), &components).await? {
            return Ok(Some(file));
        }
        match self.directory(actor, name).await? {
            Some(now) if now != directory => {
                Ok(self.files.read(Path::new(&now), &components).await?)
            }
            _ => Ok(None),
        }
    }

    /// The directory the mount `name` serves, for `actor`; `None` for an
    /// unknown mount and a mount de port.
    async fn directory(&self, actor: &Actor, name: &str) -> Result<Option<String>, ReadPageError> {
        let mount = self.get(actor, name).await?;
        Ok(mount.and_then(|mount| mount.directory().map(str::to_string)))
    }

    fn judge(&self, actor: &Actor, mount: &PageMount) -> Result<EntityRead, Denied> {
        judge_read(self.host.as_ref(), actor, mount)
    }
}

/// Whether `actor` may read `mount`: `page_mount` × `read` on it, in its
/// Projet; a concealed refusal is [`EntityRead::AsUnknown`].
pub(crate) fn judge_read(
    host: &dyn ExtensionHost,
    actor: &Actor,
    mount: &PageMount,
) -> Result<EntityRead, Denied> {
    let read = Operation::new(ResourceKind::PageMount, Verb::Read)
        .on(mount.name.as_str())
        .in_projects(mount.projects());
    authorize_entity_read(host, actor, &read)
}
