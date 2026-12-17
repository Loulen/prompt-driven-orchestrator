//! Where a request goes, by its `Host`: to PDO, or to the mount de port its
//! sub-domain of the Pages domain names. Asked before anything else of the
//! daemon's router, so a request to a mount's origin never reaches PDO's API,
//! its interface, nor its WebSocket guard.
//!
//! No Operation is judged here yet: the entry through PDO (a ticket, then the
//! mount's own cookie) judges `page_mount` × `read` in front of the proxy.

use std::sync::Arc;

use super::ports::{
    DialError, PageMountRepository, PortDialer, PortStream, PublicUrlSetting, StorageError,
};
use crate::domain::page_mount::PageMount;

/// Where a request goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostRoute {
    /// PDO's own: its API, its interface.
    Pdo,
    /// A sub-domain of the Pages domain no mount de port has: a 404.
    NotFound { label: String },
    /// The app of a mount de port, which only `pdo_origin` may frame.
    Mount {
        mount: Box<PageMount>,
        port: u16,
        pdo_origin: String,
    },
}

pub struct RoutePortMount {
    pages: Arc<dyn PageMountRepository>,
    settings: Arc<dyn PublicUrlSetting>,
    dialer: Arc<dyn PortDialer>,
}

impl RoutePortMount {
    pub fn new(
        pages: Arc<dyn PageMountRepository>,
        settings: Arc<dyn PublicUrlSetting>,
        dialer: Arc<dyn PortDialer>,
    ) -> Self {
        Self {
            pages,
            settings,
            dialer,
        }
    }

    /// Where a request to `host` (its `Host`, port included or not) goes. The
    /// host of the Public URL is always PDO's, even under the Pages domain.
    pub async fn route(&self, host: &str) -> Result<HostRoute, StorageError> {
        let pages_domain = self.settings.pages_domain().await;
        let Some(label) = pdo_kernel::pages_domain::mount_label(host, &pages_domain) else {
            return Ok(HostRoute::Pdo);
        };
        let pdo_origin = self.settings.resolve().await;
        if pdo_kernel::pages_domain::mount_label(&host_of(&pdo_origin), &pages_domain).as_deref()
            == Some(label.as_str())
        {
            return Ok(HostRoute::Pdo);
        }
        let mount = match self.pages.get(&label).await? {
            Some(mount) => mount,
            None => return Ok(HostRoute::NotFound { label }),
        };
        match mount.port() {
            Some(port) => Ok(HostRoute::Mount {
                mount: Box::new(mount),
                port,
                pdo_origin,
            }),
            // A mount de répertoire is served under `/pages/`, at PDO's origin.
            None => Ok(HostRoute::NotFound { label }),
        }
    }

    /// One connection to the app of `mount`.
    pub async fn dial(
        &self,
        mount: &PageMount,
        port: u16,
    ) -> Result<Box<dyn PortStream>, DialError> {
        self.dialer.dial(mount, port).await
    }
}

/// The host (and port) of an origin, `scheme://` dropped.
fn host_of(origin: &str) -> String {
    origin
        .split_once("://")
        .map_or(origin, |(_, rest)| rest)
        .to_string()
}
