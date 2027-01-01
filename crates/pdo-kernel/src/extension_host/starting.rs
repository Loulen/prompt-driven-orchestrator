//! The extensions of the previous daemon still starting: an installed one
//! answers its hooks with their defaults until its process is back.

use std::sync::Arc;

use super::registry::Registry;
use super::Extensions;

/// Extensions are starting, until it is dropped ([`Extensions::starting`]).
pub struct ExtensionsStarting(Arc<Registry>);

impl Drop for ExtensionsStarting {
    fn drop(&mut self) {
        self.0.starting.send_modify(|n| *n -= 1);
    }
}

impl Extensions {
    /// Say that extensions are starting: [`ExtensionHost::started`] waits
    /// until what this returns is dropped.
    ///
    /// [`ExtensionHost::started`]: super::ExtensionHost::started
    pub fn starting(&self) -> ExtensionsStarting {
        self.registry.starting.send_modify(|n| *n += 1);
        ExtensionsStarting(self.registry.clone())
    }

    pub(super) async fn all_started(&self) {
        let mut starting = self.registry.starting.subscribe();
        // The sender lives in the registry this holds: never closed.
        let _ = starting.wait_for(|n| *n == 0).await;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::ExtensionHost;
    use super::*;

    #[tokio::test]
    async fn started_waits_for_every_extension_that_is_starting() {
        let extensions = Extensions::default();
        extensions.started().await;

        let (one, other) = (extensions.starting(), extensions.starting());
        drop(one);
        let short = Duration::from_millis(20);
        let waited = tokio::time::timeout(short, extensions.started()).await;
        assert!(waited.is_err(), "one of the two is still starting");
        drop(other);
        extensions.started().await;
    }
}
