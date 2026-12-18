//! The entry to a mount de port through PDO: the open link issues a ticket
//! to the person PDO identified and may read the mount; the mount's origin
//! trades it for a session cookie; every request to the mount's origin shows
//! that cookie, whose Droits are judged again every [`RIGHTS_KEPT`].
//! Unmounting, or the archive of the mount's Run, forgets its sessions.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use pdo_kernel::authorization::{Denied, EntityRead};
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::Actor;

use super::ports::{PageMountRepository, PublicUrlSetting, StorageError};
use super::read_pages::judge_read;
use crate::domain::mount_access::{
    enter_url, relative_target, session_cookie, MountAccess, MountKey, SessionCheck, RIGHTS_KEPT,
};
use crate::domain::page_mount::PageMount;

/// The tickets and the sessions of the mounts de port, in memory: a restart
/// of the daemon asks everyone to enter again.
#[derive(Debug, Default)]
pub struct MountSessions(Mutex<MountAccess>);

impl MountSessions {
    fn access(&self) -> MutexGuard<'_, MountAccess> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Forget every ticket and session of the mount `name`.
    pub fn forget(&self, name: &str) {
        self.access().forget(name);
    }
}

/// Why the open link gave no ticket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// No mount de port has that name.
    NotFound,
    /// The reader may not read the mount.
    Refused(Denied),
    /// `to` is no path of the app.
    BadTarget,
    Storage(StorageError),
}

/// A session just opened: the `Set-Cookie` to answer and where to go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entered {
    /// `None` when the browser already holds a live session of the mount:
    /// it keeps it.
    pub set_cookie: Option<String>,
    pub to: String,
}

pub struct EnterPortMount {
    pages: Arc<dyn PageMountRepository>,
    settings: Arc<dyn PublicUrlSetting>,
    host: Arc<dyn ExtensionHost>,
    sessions: Arc<MountSessions>,
    /// How long a session's Droits are trusted ([`RIGHTS_KEPT`]).
    rights_kept: Duration,
}

impl EnterPortMount {
    pub fn new(
        pages: Arc<dyn PageMountRepository>,
        settings: Arc<dyn PublicUrlSetting>,
        host: Arc<dyn ExtensionHost>,
        sessions: Arc<MountSessions>,
    ) -> Self {
        Self {
            pages,
            settings,
            host,
            sessions,
            rights_kept: RIGHTS_KEPT,
        }
    }

    /// The same use case, trusting a session's Droits for `rights_kept`
    /// (the tests: judged at every request).
    pub fn trusting_rights_for(mut self, rights_kept: Duration) -> Self {
        self.rights_kept = rights_kept;
        self
    }

    /// The ticket of `actor` for the mount de port `mount`, going to `to`
    /// (a path of the app, `/` by default): the address of the mount's
    /// origin that trades it. Judged `page_mount` × `read` in the mount's
    /// Projet.
    pub async fn open(
        &self,
        actor: &Actor,
        mount: &PageMount,
        to: Option<&str>,
    ) -> Result<String, OpenError> {
        if mount.port().is_none() {
            return Err(OpenError::NotFound);
        }
        if judge_read(self.host.as_ref(), actor, mount).map_err(OpenError::Refused)?
            == EntityRead::AsUnknown
        {
            return Err(OpenError::NotFound);
        }
        let to = relative_target(to).ok_or(OpenError::BadTarget)?;
        let ticket = token();
        self.sessions.access().issue(
            ticket.clone(),
            actor.clone(),
            key(mount),
            to.clone(),
            Instant::now(),
        );
        let public_url = self.settings.resolve().await;
        let domain = match self.settings.pages_domain().await {
            Some(domain) => domain,
            None => pdo_kernel::pages_domain::default_pages_domain(&public_url),
        };
        let origin = pdo_kernel::pages_domain::mount_origin(&public_url, &domain, &mount.name);
        Ok(enter_url(&origin, &ticket, &to))
    }

    /// The mount `name`, if any (a mount de répertoire included).
    pub async fn mount(&self, name: &str) -> Result<Option<PageMount>, StorageError> {
        self.pages.get(name).await
    }

    /// Trade `ticket` at the origin of `mount` for a session; the browser's
    /// `cookies` (the values of `__pdo_mount`) are kept when one is a live
    /// session of the mount. `None` for a ticket used already, expired,
    /// issued for another mount, or whose holder may no longer read the
    /// mount.
    pub async fn enter(
        &self,
        mount: &PageMount,
        ticket: &str,
        cookies: &[&str],
    ) -> Option<Entered> {
        let now = Instant::now();
        let redeemed = self.sessions.access().redeem(ticket, &key(mount), now)?;
        if judge_read(self.host.as_ref(), &redeemed.actor, mount) != Ok(EntityRead::Shown) {
            return None;
        }
        if self.admitted(mount, cookies).is_some() {
            return Some(Entered {
                set_cookie: None,
                to: redeemed.to,
            });
        }
        let session = token();
        self.sessions
            .access()
            .open_session(session.clone(), redeemed.actor, key(mount), now);
        let secure = self.settings.resolve().await.starts_with("https://");
        Some(Entered {
            set_cookie: Some(session_cookie(&session, secure)),
            to: redeemed.to,
        })
    }

    /// The first of `cookies` (the values of `__pdo_mount`) that lets its
    /// holder into `mount`, if any.
    pub fn admitted(&self, mount: &PageMount, cookies: &[&str]) -> Option<String> {
        cookies
            .iter()
            .find(|session| self.admits(mount, session))
            .map(|session| session.to_string())
    }

    /// Whether the cookie `session` lets its holder into `mount`: a live
    /// session of that mount, whose Actor may still read it. A refused
    /// session ends.
    pub fn admits(&self, mount: &PageMount, session: &str) -> bool {
        let now = Instant::now();
        let check = self
            .sessions
            .access()
            .check(session, &key(mount), now, self.rights_kept);
        match check {
            SessionCheck::Valid => true,
            SessionCheck::Missing => false,
            SessionCheck::Judge(actor) => {
                let granted =
                    judge_read(self.host.as_ref(), &actor, mount) == Ok(EntityRead::Shown);
                let mut access = self.sessions.access();
                if granted {
                    access.judged(session, now);
                } else {
                    access.end(session);
                }
                granted
            }
        }
    }
}

fn key(mount: &PageMount) -> MountKey {
    MountKey {
        name: mount.name.clone(),
        created_at: mount.created_at.clone(),
    }
}

/// An opaque random token: 244 bits from two v4 UUIDs.
fn token() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}
