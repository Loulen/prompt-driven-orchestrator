//! What the daemon gives its extension host once its resources are open.

use std::path::PathBuf;
use std::sync::Arc;

use crate::attributes::AttributeStore;
use crate::event_bus::EventBus;

/// What the daemon gives its extension host once its resources are open.
pub struct HostServices {
    /// Where the entity attributes are stored.
    pub attributes: Arc<dyn AttributeStore>,
    /// The bus whose events the extensions observe (the JSON of `/ws`).
    pub bus: Arc<dyn EventBus>,
    /// The folder holding one data folder per extension
    /// (`~/.pdo/extensions`).
    pub data_root: PathBuf,
}
