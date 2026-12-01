//! The instance's Public URL an extension reads through its `Host` (API
//! 0.40): the same as the agents' and the pages', resolved fresh at each read.

use std::sync::{Arc, Weak};

use pdo_extension_api::PublicUrlRead;
use pdo_kernel::extension_host::{unplugged_public_url, PublicUrls};

use crate::Platform;

/// The platform context, as what resolves the extensions' Public URL. Weak:
/// the extensions must not keep the platform alive past the daemon.
pub struct ExtensionPublicUrl(Weak<Platform>);

impl ExtensionPublicUrl {
    pub fn of(platform: &Arc<Platform>) -> Self {
        Self(Arc::downgrade(platform))
    }
}

impl PublicUrls for ExtensionPublicUrl {
    /// `stored → env → default`; once the daemon is stopping, the stored
    /// setting is no longer read: `PDO_PUBLIC_URL`, else the API's default.
    fn resolve(&self) -> PublicUrlRead {
        match self.0.upgrade() {
            Some(platform) => Box::pin(async move { platform.public_url().await }),
            None => unplugged_public_url(),
        }
    }
}
