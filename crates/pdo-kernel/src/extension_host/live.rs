//! The registry while the daemon runs: an extension added (installed) or
//! removed, and the event that tells the interface.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use pdo_extension_api::{Extension, ExtensionContext, Manifest};
use serde_json::Value;

use super::registry::Registered;
use super::Extensions;
use crate::delivery::Delivery;
use crate::registration::{check_manifests, RegistrationError};

/// The `type` of the event the bus carries when an extension is added to the
/// registry or removed from it: the interface reads `GET /ext` again.
pub const EXTENSIONS_CHANGED: &str = "extensions_changed";

fn extensions_changed() -> Value {
    serde_json::json!({ "type": EXTENSIONS_CHANGED })
}

impl Extensions {
    /// Add `extension` to the registry while the daemon runs (an extension
    /// installed): the same checks as at startup (a valid id nobody uses, a
    /// compatible API version), then, once the host started, its data folder
    /// and its `start`. Announces `extensions_changed` on the bus.
    ///
    /// Refused, the registry is unchanged and the extension was never
    /// started. The extension is not told anything on refusal.
    pub fn add(&self, extension: Box<dyn Extension>) -> Result<(), RegistrationError> {
        let extension: Arc<dyn Extension> = Arc::from(extension);
        let manifest = extension.manifest();
        let registered = Arc::new(Registered {
            delivery: Delivery::start(manifest.id.clone(), extension.clone()),
            manifest,
            extension,
        });
        self.registry.change(|list| {
            let mut manifests: Vec<&Manifest> = list.iter().map(|r| &r.manifest).collect();
            manifests.push(&registered.manifest);
            check_manifests(manifests)?;
            list.push(registered.clone());
            Ok::<(), RegistrationError>(())
        })?;
        tracing::info!(
            "extension `{}` {} added (extension API {})",
            registered.manifest.id,
            registered.manifest.version,
            registered.manifest.api_version
        );
        if let Some(data_root) = self.registry.data_root.get() {
            self.start_one(&registered, data_root);
        }
        self.broadcast(extensions_changed());
        Ok(())
    }

    /// Put `extension` in the place of the registered extension of the same id
    /// (an extension updated), in one step: there is no moment when the id is
    /// unregistered, so an extension that answers `authorize` never leaves a
    /// gap. Its manifest is checked like an added one's. `Ok(false)`: no
    /// extension has that id, nothing changed. Announces `extensions_changed`.
    pub fn replace(&self, extension: Box<dyn Extension>) -> Result<bool, RegistrationError> {
        let extension: Arc<dyn Extension> = Arc::from(extension);
        let manifest = extension.manifest();
        let registered = Arc::new(Registered {
            delivery: Delivery::start(manifest.id.clone(), extension.clone()),
            manifest,
            extension,
        });
        let replaced = self.registry.change(|list| {
            let Some(position) = list
                .iter()
                .position(|r| r.manifest.id == registered.manifest.id)
            else {
                return Ok(false);
            };
            let mut manifests: Vec<&Manifest> = list
                .iter()
                .filter(|r| r.manifest.id != registered.manifest.id)
                .map(|r| &r.manifest)
                .collect();
            manifests.push(&registered.manifest);
            check_manifests(manifests)?;
            list[position] = registered.clone();
            Ok::<bool, RegistrationError>(true)
        })?;
        if !replaced {
            return Ok(false);
        }
        tracing::info!(
            "extension `{}` replaced by version {} (extension API {})",
            registered.manifest.id,
            registered.manifest.version,
            registered.manifest.api_version
        );
        if let Some(data_root) = self.registry.data_root.get() {
            self.start_one(&registered, data_root);
        }
        self.broadcast(extensions_changed());
        Ok(true)
    }

    /// Take extension `id` out of the registry (an extension removed): it
    /// answers nothing from now on and stops receiving events. `false` when
    /// no extension has that id. Announces `extensions_changed` on the bus.
    pub fn remove(&self, id: &str) -> bool {
        let removed = self.registry.change(|list| {
            let before = list.len();
            list.retain(|r| r.manifest.id != id);
            list.len() != before
        });
        if removed {
            tracing::info!("extension `{id}` removed");
            self.registry.impose(id, None);
            self.broadcast(extensions_changed());
        }
        removed
    }

    /// Tell the interface that what it shows of the extensions changed (an
    /// installed extension started, failed…): it reads `GET /ext` and the list
    /// of the instance's extensions again.
    pub fn announce_changed(&self) {
        self.broadcast(extensions_changed());
    }

    /// Whether an extension `id` is registered.
    pub fn contains(&self, id: &str) -> bool {
        self.registry.snapshot().iter().any(|r| r.manifest.id == id)
    }

    /// Give `registered` its data folder and call its `start`.
    pub(super) fn start_one(&self, registered: &Registered, data_root: &std::path::Path) {
        let id = &registered.manifest.id;
        let data_dir = data_root.join(id);
        if let Err(e) = std::fs::create_dir_all(&data_dir) {
            tracing::error!(
                "failed to create the data folder {} of extension `{id}`: {e}",
                data_dir.display()
            );
        }
        let context = ExtensionContext::new(data_dir).with_host(self.host_of(id));
        if catch_unwind(AssertUnwindSafe(|| registered.extension.start(&context))).is_err() {
            tracing::error!("extension `{id}` panicked in start");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attributes::NoAttributes;
    use crate::event_bus::{BroadcastEventBus, EventBus};
    use crate::extension_host::{ExtensionHost, HostServices};
    use pdo_extension_api::Authorization;
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// Records where it was started and what it saw; refuses every Operation
    /// when told to.
    #[derive(Clone)]
    struct Live {
        id: &'static str,
        version: &'static str,
        refuses: bool,
        started_in: Arc<Mutex<Vec<PathBuf>>>,
        seen: Arc<Mutex<Vec<Value>>>,
    }

    impl Live {
        fn new(id: &'static str) -> Self {
            Self {
                id,
                version: "1.0.0",
                refuses: false,
                started_in: Arc::default(),
                seen: Arc::default(),
            }
        }
    }

    impl Extension for Live {
        fn manifest(&self) -> Manifest {
            Manifest::new(self.id, self.id, self.version)
        }
        fn start(&self, context: &ExtensionContext) {
            self.started_in
                .lock()
                .unwrap()
                .push(context.data_dir.clone());
        }
        fn authorize(&self, _actor: &crate::Actor, _operation: &crate::Operation) -> Authorization {
            if self.refuses {
                Authorization::deny("no")
            } else {
                Authorization::Allow
            }
        }
        fn on_event(&self, event: &Value) {
            self.seen.lock().unwrap().push(event.clone());
        }
    }

    fn started(extensions: &Extensions, root: &std::path::Path) -> Arc<BroadcastEventBus> {
        let bus = Arc::new(BroadcastEventBus::new(32));
        extensions.start(HostServices {
            attributes: Arc::new(NoAttributes),
            bus: bus.clone(),
            data_root: root.to_path_buf(),
        });
        bus
    }

    async fn eventually(check: impl Fn() -> bool) {
        for _ in 0..100 {
            if check() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("timed out");
    }

    #[tokio::test]
    async fn an_extension_added_once_started_gets_its_data_folder_and_its_start() {
        let root = tempfile::tempdir().unwrap();
        let extensions = Extensions::register(vec![]).unwrap();
        let _bus = started(&extensions, root.path());
        let late = Live::new("late");

        extensions.add(Box::new(late.clone())).unwrap();

        assert!(extensions.contains("late"));
        assert_eq!(*late.started_in.lock().unwrap(), [root.path().join("late")]);
        assert!(root.path().join("late").is_dir());
        assert_eq!(
            extensions.iter().map(|(m, _)| m.id).collect::<Vec<_>>(),
            ["late"]
        );
        assert_eq!(extensions.installed(), ["late"]);
    }

    #[tokio::test]
    async fn an_extension_added_before_the_start_is_started_with_the_others() {
        let root = tempfile::tempdir().unwrap();
        let extensions = Extensions::register(vec![]).unwrap();
        let early = Live::new("early");
        extensions.add(Box::new(early.clone())).unwrap();
        assert!(
            early.started_in.lock().unwrap().is_empty(),
            "the host is not started yet"
        );

        let _bus = started(&extensions, root.path());

        assert_eq!(
            *early.started_in.lock().unwrap(),
            [root.path().join("early")]
        );
    }

    #[tokio::test]
    async fn an_id_already_registered_or_invalid_is_refused_and_nothing_changes() {
        let root = tempfile::tempdir().unwrap();
        let first = Live::new("one");
        let extensions = Extensions::register(vec![Box::new(first)]).unwrap();
        let _bus = started(&extensions, root.path());
        let twin = Live::new("one");
        let bad = Live::new("Bad Id");

        assert_eq!(
            extensions.add(Box::new(twin.clone())),
            Err(RegistrationError::DuplicateId { id: "one".into() })
        );
        assert!(matches!(
            extensions.add(Box::new(bad.clone())),
            Err(RegistrationError::InvalidId { .. })
        ));

        assert_eq!(extensions.len(), 1);
        assert!(
            twin.started_in.lock().unwrap().is_empty(),
            "a refused one never starts"
        );
        assert!(bad.started_in.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_added_extension_answers_the_hooks_and_a_removed_one_stops() {
        let root = tempfile::tempdir().unwrap();
        let extensions = Extensions::register(vec![]).unwrap();
        let _bus = started(&extensions, root.path());
        let operation = crate::Operation::new(crate::ResourceKind::Run, crate::Verb::Create);
        assert!(extensions
            .authorize(&crate::Actor::LocalOperator, &operation)
            .is_allowed());
        let mut strict = Live::new("strict");
        strict.refuses = true;

        extensions.add(Box::new(strict)).unwrap();
        assert!(!extensions
            .authorize(&crate::Actor::LocalOperator, &operation)
            .is_allowed());
        assert!(!extensions.allows_everything());

        assert!(extensions.remove("strict"));
        assert!(!extensions.remove("strict"), "gone already");
        assert!(extensions
            .authorize(&crate::Actor::LocalOperator, &operation)
            .is_allowed());
        assert!(extensions.allows_everything());
    }

    #[tokio::test]
    async fn a_replaced_extension_takes_the_place_of_the_old_one_in_one_step() {
        let root = tempfile::tempdir().unwrap();
        let extensions = Extensions::register(vec![]).unwrap();
        let bus = started(&extensions, root.path());
        let mut strict = Live::new("strict");
        strict.refuses = true;
        extensions.add(Box::new(strict)).unwrap();
        let mut events = bus.subscribe();
        let mut next = Live::new("strict");
        next.version = "2.0.0";
        next.refuses = true;
        let next_seen = next.clone();

        assert_eq!(extensions.replace(Box::new(next)), Ok(true));

        let versions: Vec<_> = extensions.iter().map(|(m, _)| m.version).collect();
        assert_eq!(versions, ["2.0.0"], "one extension, the new version");
        let operation = crate::Operation::new(crate::ResourceKind::Run, crate::Verb::Create);
        assert!(
            !extensions
                .authorize(&crate::Actor::LocalOperator, &operation)
                .is_allowed(),
            "the new one answers"
        );
        assert_eq!(
            *next_seen.started_in.lock().unwrap(),
            [root.path().join("strict")]
        );
        assert_eq!(events.recv().await.unwrap()["type"], EXTENSIONS_CHANGED);
    }

    #[tokio::test]
    async fn replacing_an_extension_nobody_registered_changes_nothing() {
        let extensions = Extensions::register(vec![]).unwrap();
        assert_eq!(extensions.replace(Box::new(Live::new("ghost"))), Ok(false));
        assert_eq!(extensions.len(), 0);
    }

    #[tokio::test]
    async fn the_events_of_the_bus_reach_an_extension_added_later() {
        let root = tempfile::tempdir().unwrap();
        let extensions = Extensions::register(vec![]).unwrap();
        let bus = started(&extensions, root.path());
        let late = Live::new("late");
        extensions.add(Box::new(late.clone())).unwrap();

        bus.publish(serde_json::json!({ "type": "ping" }));

        eventually(|| {
            late.seen
                .lock()
                .unwrap()
                .iter()
                .any(|e| e["type"] == "ping")
        })
        .await;
    }

    #[tokio::test]
    async fn adding_and_removing_announce_that_the_extensions_changed() {
        let root = tempfile::tempdir().unwrap();
        let extensions = Extensions::register(vec![]).unwrap();
        let bus = started(&extensions, root.path());
        let mut events = bus.subscribe();

        extensions.add(Box::new(Live::new("one"))).unwrap();
        assert_eq!(events.recv().await.unwrap()["type"], EXTENSIONS_CHANGED);

        extensions.remove("one");
        assert_eq!(events.recv().await.unwrap()["type"], EXTENSIONS_CHANGED);
    }
}
