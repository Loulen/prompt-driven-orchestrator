//! Where a request goes, by its `Host`: to PDO, or to the mount de port its
//! sub-domain of the Pages domain names. Asked before anything else of the
//! daemon's router, so a request to a mount's origin never reaches PDO's API,
//! its interface, nor its WebSocket guard.
//!
//! No Operation is judged here: the entry through PDO (a ticket, then the
//! mount's own cookie, `enter_port_mount`) judges `page_mount` × `read` in
//! front of the proxy.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::ports::{
    DialError, PageMountRepository, PortDialer, PortStream, PublicUrlSetting, StorageError,
};
use crate::domain::page_mount::PageMount;
use crate::domain::port_proxy::DialCause;

/// Where a request goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostRoute {
    /// PDO's own: its API, its interface.
    Pdo,
    /// A sub-domain of the Pages domain no mount de port has: a 404, which
    /// only `pdo_origin` may frame.
    NotFound { label: String, pdo_origin: String },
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

/// How many connections one mount de port carries at once: what a few tabs
/// of an app open (six per origin, plus its WebSockets), bounded so one app
/// never fills the link of a Runner whose Run's control traffic shares it.
pub const MAX_CONNECTIONS_PER_MOUNT: usize = 32;

/// How long a connection waits for one of the others to end, past the bound.
const BUSY_WAIT: Duration = Duration::from_secs(10);

pub struct RoutePortMount {
    pages: Arc<dyn PageMountRepository>,
    settings: Arc<dyn PublicUrlSetting>,
    dialer: Arc<dyn PortDialer>,
    /// The Pages domain last read, and when.
    domain: Mutex<Option<(Instant, String)>>,
    /// The connections each mount may still open, by name.
    open: Mutex<HashMap<String, Arc<Semaphore>>>,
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
            open: Mutex::default(),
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
            None => return Ok(HostRoute::NotFound { label, pdo_origin }),
        };
        match mount.port() {
            Some(port) => Ok(HostRoute::Mount {
                mount: Box::new(mount),
                port,
                pdo_origin,
            }),
            // A mount de répertoire is served under `/pages/`, at PDO's origin.
            None => Ok(HostRoute::NotFound { label, pdo_origin }),
        }
    }

    /// One connection to the app of `mount`, at most
    /// [`MAX_CONNECTIONS_PER_MOUNT`] of them at once: past it, the next waits
    /// for one to end, then is refused.
    pub async fn dial(
        &self,
        mount: &PageMount,
        port: u16,
    ) -> Result<Box<dyn PortStream>, DialError> {
        let bound = self
            .open
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(mount.name.clone())
            .or_insert_with(|| Arc::new(Semaphore::new(MAX_CONNECTIONS_PER_MOUNT)))
            .clone();
        let permit = match tokio::time::timeout(BUSY_WAIT, bound.acquire_owned()).await {
            Ok(Ok(permit)) => permit,
            _ => {
                return Err(DialError {
                    cause: DialCause::Busy,
                    port,
                    machine: format!("the mount `{}`", mount.name),
                    reason: format!("{MAX_CONNECTIONS_PER_MOUNT} connections open"),
                })
            }
        };
        let stream = self.dialer.dial(mount, port).await?;
        Ok(Box::new(Bounded {
            stream,
            _permit: permit,
        }))
    }
}

/// A connection that gives its place back once dropped.
struct Bounded {
    stream: Box<dyn PortStream>,
    _permit: OwnedSemaphorePermit,
}

impl AsyncRead for Bounded {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for Bounded {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

/// The host (and port) of an origin, `scheme://` dropped.
fn host_of(origin: &str) -> String {
    origin
        .split_once("://")
        .map_or(origin, |(_, rest)| rest)
        .to_string()
}
