//! What the daemon registers for an installed extension: an [`Extension`]
//! that answers from its handshake. The core's contexts cannot tell it from a
//! compiled extension.
//!
//! Only the declarations cross the channel in this version: `manifest`, `ui`
//! and (by the relay, not here) the routes. Every other hook keeps the trait's
//! neutral default until the tickets that carry them.

use pdo_extension_api::channel::Handshake;
use pdo_extension_api::{Extension, Manifest, UiContributions};

/// The registered face of an installed extension.
pub struct RemoteExtension {
    manifest: Manifest,
    ui: Option<UiContributions>,
}

impl RemoteExtension {
    pub fn new(handshake: &Handshake) -> Self {
        Self {
            manifest: handshake.manifest.clone(),
            ui: handshake.ui.clone(),
        }
    }
}

impl Extension for RemoteExtension {
    fn manifest(&self) -> Manifest {
        self.manifest.clone()
    }

    fn ui(&self) -> Option<UiContributions> {
        self.ui.clone()
    }
}
