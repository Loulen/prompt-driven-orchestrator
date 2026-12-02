//! The relay of the bus to the extensions, once the host is started.

use std::sync::Arc;

use serde_json::Value;
use tokio::sync::broadcast::error::RecvError;

use super::{ExtensionHost, Extensions};

impl Extensions {
    /// Hand every event of the bus subscription `events` to the extensions.
    pub(super) fn relay(&self, mut events: tokio::sync::broadcast::Receiver<Value>) {
        // Weak: the relay must not keep the extensions (and their delivery
        // threads) alive once the daemon dropped them.
        let registry = Arc::downgrade(&self.registry);
        tokio::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(event) => match registry.upgrade() {
                        Some(registry) => Extensions { registry }.publish(&event),
                        None => break,
                    },
                    Err(RecvError::Lagged(n)) => {
                        tracing::warn!("the extensions missed {n} events of the bus")
                    }
                    Err(RecvError::Closed) => break,
                }
            }
        });
    }
}
