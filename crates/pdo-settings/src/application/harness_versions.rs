//! The versions of the harnesses installed on the daemon's machine, as the
//! pickers' catalogues read them: what an extension compares with the
//! versions its Runners declare. A read of the daemon, never a gesture: it
//! asks nothing.

use std::collections::BTreeMap;

use crate::Settings;

impl Settings {
    /// Harness name → its binary's `--version`, for every harness of the
    /// registry (embedded or declared) whose binary is installed and
    /// answered. Served from the catalogue cache, whose version is checked
    /// again in the background past its window (a minute by default).
    pub async fn harness_versions(&self) -> BTreeMap<String, String> {
        self.harnesses.versions().await
    }
}
