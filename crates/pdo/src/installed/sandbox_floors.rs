//! The Plancher imposé of the Sandbox each installed extension poses
//! (`Host::impose_sandbox`), kept across the daemon's restarts.
//!
//! An installed extension answers a moment after the daemon starts, which
//! places Runs meanwhile. As for what it vetoes (`supervisor.rs`, `boot`), the
//! daemon starts from what it knew of it: the floor holds before its process
//! is there, while it is down and if it never comes back, until the extension
//! lifts it or is removed.

use std::sync::{Arc, Mutex, OnceLock};

use pdo_extension_api::SandboxFloor;
use pdo_kernel::extension_host::Extensions;

use super::store::{Record, Store};

/// The floors of the installed extensions: the registry holds what applies,
/// the store what a restarted daemon puts back.
#[derive(Clone, Default)]
pub(super) struct SandboxFloors {
    extensions: Extensions,
    store: Arc<OnceLock<Store>>,
    /// One write at a time.
    writing: Arc<Mutex<()>>,
}

impl SandboxFloors {
    pub(super) fn new(extensions: Extensions) -> Self {
        Self {
            extensions,
            ..Self::default()
        }
    }

    /// Put back the floors the extensions of `records` posed under the
    /// previous daemon, and keep them in `store` from now on. Before any Run
    /// is placed.
    pub(super) fn restore(&self, store: &Store, records: &[Record]) {
        let kept = store.load_floors();
        for record in records {
            if let Some(floor) = kept.get(&record.id) {
                self.extensions
                    .host_of(&record.id)
                    .impose_sandbox(Some(*floor));
            }
        }
        let _ = self.store.set(store.clone());
    }

    /// Have extension `id` pose `floor`, whatever its process said.
    pub(super) fn set(&self, id: &str, floor: Option<SandboxFloor>) {
        self.extensions.host_of(id).impose_sandbox(floor);
        self.keep(id);
    }

    /// Keep what extension `id` poses now. Read under the lock, so the last
    /// of two writes keeps what holds.
    pub(super) fn keep(&self, id: &str) {
        let Some(store) = self.store.get() else {
            return;
        };
        let _one_at_a_time = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let mut kept = store.load_floors();
        let before = match self.extensions.sandbox_floor_of(id) {
            Some(floor) => kept.insert(id.to_string(), floor),
            None => kept.remove(id),
        };
        if before == kept.get(id).copied() {
            return;
        }
        if let Err(e) = store.save_floors(&kept) {
            tracing::error!(
                "the Sandbox extension `{id}` imposes, or no longer does, cannot be kept: \
                 a restart of the daemon will not know it until the extension starts: {e}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use pdo_extension_api::{Extension, Manifest};
    use pdo_kernel::extension_host::ExtensionHost;

    use super::super::store::Origin;
    use super::*;

    struct Named(&'static str);
    impl Extension for Named {
        fn manifest(&self) -> Manifest {
            Manifest::new(self.0, self.0, "0.0.0")
        }
    }

    fn record(id: &str) -> Record {
        Record {
            id: id.into(),
            name: id.into(),
            version: "1.0.0".into(),
            dir: "/bin".into(),
            executable: "extension".into(),
            origin: Origin::File { path: "/x".into() },
            handshake: None,
        }
    }

    /// A daemon started over `store`, `a` and `b` installed.
    fn started(store: &Store) -> (Extensions, SandboxFloors) {
        let extensions =
            Extensions::register(vec![Box::new(Named("a")), Box::new(Named("b"))]).unwrap();
        let floors = SandboxFloors::new(extensions.clone());
        floors.restore(store, &[record("a"), record("b")]);
        (extensions, floors)
    }

    fn imposing(extensions: &Extensions) -> Option<String> {
        extensions.imposed_sandbox().map(|imposed| imposed.names())
    }

    #[test]
    fn a_daemon_restarted_puts_back_what_each_extension_posed_until_it_lifts_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let (extensions, floors) = started(&store);
        assert_eq!(imposing(&extensions), None);
        for id in ["a", "b"] {
            extensions
                .host_of(id)
                .impose_sandbox(Some(SandboxFloor::Sandboxed));
            floors.keep(id);
        }

        let (extensions, floors) = started(&store);
        assert_eq!(imposing(&extensions).as_deref(), Some("a, b"));
        floors.set("a", None);
        assert_eq!(imposing(&extensions).as_deref(), Some("b"));

        let (extensions, _) = started(&store);
        assert_eq!(imposing(&extensions).as_deref(), Some("b"));
    }

    #[test]
    fn a_floor_whose_extension_is_no_longer_installed_is_not_put_back() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let (_, floors) = started(&store);
        floors.set("a", Some(SandboxFloor::Sandboxed));

        let extensions = Extensions::register(vec![Box::new(Named("a"))]).unwrap();
        SandboxFloors::new(extensions.clone()).restore(&store, &[record("b")]);
        assert_eq!(imposing(&extensions), None);
    }
}
