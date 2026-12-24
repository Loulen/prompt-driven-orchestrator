//! The Plancher imposé of the Sandbox: what each extension posed through
//! [`Host::impose_sandbox`](pdo_extension_api::Host::impose_sandbox), and what
//! holds of it now.

use pdo_extension_api::SandboxFloor;

use super::{Extensions, Registry};

/// The Plancher imposé that holds now: the highest one posed, and who poses
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImposedSandbox {
    pub floor: SandboxFloor,
    /// Every extension that poses that floor, in registration order. Never
    /// empty.
    pub by: Vec<ImposingExtension>,
}

/// An extension that imposes the Sandbox, as its manifest names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImposingExtension {
    pub id: String,
    pub name: String,
}

impl ImposedSandbox {
    /// Who imposes it, as a sentence reads them: `A`, `A, B`.
    pub fn names(&self) -> String {
        let names: Vec<&str> = self.by.iter().map(|e| e.name.as_str()).collect();
        names.join(", ")
    }
}

impl Extensions {
    /// The floor extension `id` poses itself, whatever the others pose.
    pub fn sandbox_floor_of(&self, id: &str) -> Option<SandboxFloor> {
        self.registry.floors().get(id).copied()
    }

    /// The highest floor among those the registered extensions pose. One
    /// posed by an extension removed since does not hold.
    pub(super) fn imposed_floor(&self) -> Option<ImposedSandbox> {
        let floors = self.registry.floors().clone();
        let floor = *self
            .registry
            .snapshot()
            .iter()
            .filter_map(|r| floors.get(&r.manifest.id))
            .max()?;
        let by = self
            .registry
            .snapshot()
            .iter()
            .filter(|r| floors.get(&r.manifest.id) == Some(&floor))
            .map(|r| ImposingExtension {
                id: r.manifest.id.clone(),
                name: r.manifest.name.clone(),
            })
            .collect::<Vec<_>>();
        (!by.is_empty()).then_some(ImposedSandbox { floor, by })
    }
}

impl Registry {
    /// `id` poses `floor`, or lifts its own (`None`). A Run may wait because
    /// of the floor lifted: the waiting Runs are asked again.
    pub(super) fn impose(&self, id: &str, floor: Option<SandboxFloor>) {
        let before = {
            let mut floors = self.floors();
            match floor {
                Some(floor) => floors.insert(id.to_string(), floor),
                None => floors.remove(id),
            }
        };
        if before == floor {
            return;
        }
        match floor {
            Some(floor) => tracing::info!(
                "extension `{id}` imposes the Sandbox on the embedded Runner ({floor:?})"
            ),
            None => tracing::info!("extension `{id}` no longer imposes the Sandbox"),
        }
        if before > floor {
            if let Some(signals) = self.runner_signals.get() {
                signals.place_freed();
            }
        }
    }

    fn floors(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::BTreeMap<String, SandboxFloor>> {
        self.sandbox_floors
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use pdo_extension_api::{Extension, Manifest, RunnerId};

    use super::*;
    use crate::extension_host::{ExtensionHost, RunnerSignals};

    struct Named(&'static str, &'static str);
    impl Extension for Named {
        fn manifest(&self) -> Manifest {
            Manifest::new(self.0, self.1, "0.0.0")
        }
    }

    #[derive(Default)]
    struct Walks(Mutex<usize>);
    impl RunnerSignals for Walks {
        fn lost(&self, _runner: &RunnerId, _detail: &str) {}
        fn place_freed(&self) {
            *self.0.lock().unwrap() += 1;
        }
    }

    fn two() -> Extensions {
        Extensions::register(vec![
            Box::new(Named("a", "Alpha")),
            Box::new(Named("b", "Beta")),
        ])
        .unwrap()
    }

    #[test]
    fn nothing_is_imposed_until_an_extension_poses_it_and_once_it_lifts_it() {
        let extensions = two();
        assert_eq!(extensions.imposed_sandbox(), None);
        let host = extensions.host_of("a");
        host.impose_sandbox(Some(SandboxFloor::Sandboxed));
        let imposed = extensions.imposed_sandbox().unwrap();
        assert_eq!(imposed.floor, SandboxFloor::Sandboxed);
        assert_eq!(imposed.names(), "Alpha");
        host.impose_sandbox(None);
        assert_eq!(extensions.imposed_sandbox(), None);
    }

    #[test]
    fn a_floor_two_extensions_pose_holds_until_both_lift_it() {
        let extensions = two();
        let (a, b) = (extensions.host_of("a"), extensions.host_of("b"));
        b.impose_sandbox(Some(SandboxFloor::Sandboxed));
        a.impose_sandbox(Some(SandboxFloor::Sandboxed));
        assert_eq!(extensions.imposed_sandbox().unwrap().names(), "Alpha, Beta");
        a.impose_sandbox(None);
        assert_eq!(extensions.imposed_sandbox().unwrap().names(), "Beta");
        b.impose_sandbox(None);
        assert_eq!(extensions.imposed_sandbox(), None);
    }

    #[tokio::test]
    async fn the_floor_of_an_extension_removed_goes_with_it() {
        let extensions = two();
        let walks = Arc::new(Walks::default());
        extensions.serve_runner_signals(walks.clone());
        extensions
            .host_of("a")
            .impose_sandbox(Some(SandboxFloor::Sandboxed));
        extensions.remove("a");
        assert_eq!(extensions.imposed_sandbox(), None);
        assert_eq!(*walks.0.lock().unwrap(), 1, "the waiting Runs asked again");
        extensions.add(Box::new(Named("a", "Alpha"))).unwrap();
        assert_eq!(extensions.imposed_sandbox(), None, "it poses it again");
    }

    #[test]
    fn only_a_floor_lifted_asks_the_waiting_runs_again() {
        let extensions = two();
        let walks = Arc::new(Walks::default());
        extensions.serve_runner_signals(walks.clone());
        let host = extensions.host_of("a");
        host.impose_sandbox(None);
        host.impose_sandbox(Some(SandboxFloor::Sandboxed));
        host.impose_sandbox(Some(SandboxFloor::Sandboxed));
        assert_eq!(*walks.0.lock().unwrap(), 0);
        host.impose_sandbox(None);
        host.impose_sandbox(None);
        assert_eq!(*walks.0.lock().unwrap(), 1);
    }
}
