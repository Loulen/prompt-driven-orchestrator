//! Where a request goes, by its `Host`: to PDO, or to the mount de port its
//! sub-domain of the Pages domain names. Asked before anything else of the
//! daemon's router, so a request to a mount's origin never reaches PDO's API,
//! its interface, nor its WebSocket guard.
//!
//! No Operation is judged here: the entry through PDO (a ticket, then the
//! mount's own cookie, `enter_port_mount`) judges `page_mount` × `read` in
//! front of the proxy.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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

/// How long the Pages domain read for the routing is kept: every request of
/// the daemon is routed, PDO's own included, and a changed domain may take
/// this long to apply.
const DOMAIN_KEPT: Duration = Duration::from_secs(2);

pub struct RoutePortMount {
    pages: Arc<dyn PageMountRepository>,
    settings: Arc<dyn PublicUrlSetting>,
    dialer: Arc<dyn PortDialer>,
    /// The Pages domain last read, and when.
    domain: Mutex<Option<(Instant, String)>>,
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
            domain: Mutex::new(None),
        }
    }

    /// The Pages domain, read at most every [`DOMAIN_KEPT`]. A failed read
    /// keeps the last domain read; with none, `None`: every request is PDO's.
    async fn pages_domain(&self) -> Option<String> {
        let kept = self.domain.lock().ok().and_then(|kept| kept.clone());
        if let Some((read_at, domain)) = &kept {
            if read_at.elapsed() < DOMAIN_KEPT {
                return Some(domain.clone());
            }
        }
        match self.settings.pages_domain().await {
            Some(domain) => {
                if let Ok(mut kept) = self.domain.lock() {
                    *kept = Some((Instant::now(), domain.clone()));
                }
                Some(domain)
            }
            None => kept.map(|(_, domain)| domain),
        }
    }

    /// Where a request to `host` (its `Host`, port included or not) goes. The
    /// host of the Public URL is always PDO's, even under the Pages domain.
    pub async fn route(&self, host: &str) -> Result<HostRoute, StorageError> {
        let Some(pages_domain) = self.pages_domain().await else {
            return Ok(HostRoute::Pdo);
        };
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
