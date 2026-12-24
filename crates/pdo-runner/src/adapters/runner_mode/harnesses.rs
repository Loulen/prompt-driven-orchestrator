//! The versions of the harnesses `pdo runner` carries (runner contract
//! revision 10): probed at its start, every `--harness-probe-ms` (10 minutes
//! by default) and before each launch of a node, in the background, one probe
//! at a time. Its `Welcome` declares what the last probe read; a probe that
//! reads something else sends it to the daemon
//! ([`RunnerEvent::HarnessVersions`]), so a harness updated on the machine is
//! seen without restarting the Runner.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use pdo_harness::application::ports::BinaryProbe;
use pdo_harness::domain::registry::HarnessRegistry;
use tracing::info;

use super::RunnerSide;
use crate::domain::contract::{HarnessVersions, RunnerEvent, HARNESS_VERSIONS_REVISION};
use crate::domain::harness_versions::{HarnessDeclaration, Probed};

/// What the Runner declares of its harnesses, and whether a probe runs.
#[derive(Default)]
pub(crate) struct HarnessProbe {
    declaration: Mutex<HarnessDeclaration>,
    probing: AtomicBool,
}

impl HarnessProbe {
    fn declaration(&self) -> std::sync::MutexGuard<'_, HarnessDeclaration> {
        self.declaration.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl RunnerSide {
    /// What the `Welcome` of a link settled on `revision` declares: the
    /// versions the last probe read, none below revision 10.
    pub(super) fn welcome_harnesses(&self, revision: u32) -> Option<HarnessVersions> {
        if revision < HARNESS_VERSIONS_REVISION {
            return None;
        }
        self.harnesses.declaration().welcome()
    }

    /// Probe the harnesses in the background, unless a probe already runs
    /// or the Runner probes none (`--harness-probe-ms 0`).
    pub(super) fn probe_harnesses_soon(self: &Arc<Self>) {
        if self.options.harness_probe.is_zero()
            || self.harnesses.probing.swap(true, Ordering::SeqCst)
        {
            return;
        }
        let side = self.clone();
        drop(tokio::task::spawn_blocking(move || {
            let registry = pdo_harness::adapters::descriptor_file::load(&side.home);
            let probed = installed_versions(
                &registry,
                &pdo_harness::adapters::binary_probe::InstalledBinaries,
            );
            side.harnesses.probing.store(false, Ordering::SeqCst);
            side.declare_harnesses(probed);
        }));
    }

    /// A probe ended: what it read is known, and sent to a link of revision
    /// 10 that was told something else.
    pub(super) fn declare_harnesses(&self, probed: Probed) {
        let changed = {
            let mut declaration = self.harnesses.declaration();
            declaration.probed(probed);
            if self.link.revision() < HARNESS_VERSIONS_REVISION {
                return;
            }
            declaration.to_send()
        };
        if let Some(harnesses) = changed {
            info!(
                "pdo runner `{}`: harness versions now {harnesses:?}",
                self.options.name
            );
            self.embedded
                .emit(RunnerEvent::HarnessVersions { harnesses });
        }
    }
}

/// Every harness of `registry` whose binary `probe` finds installed, with
/// what its `--version` answered.
pub(super) fn installed_versions(registry: &HarnessRegistry, probe: &dyn BinaryProbe) -> Probed {
    registry
        .listing()
        .into_iter()
        .filter(|h| probe.installed(&h.binary))
        .map(|h| {
            let version = probe.version(&h.binary);
            (h.name, version)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdo_harness::domain::catalogue::Catalogue;

    /// `claude` and `pi` installed; `pi` answers no version.
    struct TwoInstalled;

    impl BinaryProbe for TwoInstalled {
        fn installed(&self, binary: &str) -> bool {
            matches!(binary, "claude" | "pi")
        }
        fn version(&self, binary: &str) -> Option<String> {
            (binary == "claude").then(|| "2.1.355 (Claude Code)".to_string())
        }
        fn catalogue(&self, _binary: &str) -> Catalogue {
            Catalogue::default()
        }
    }

    #[test]
    fn only_the_installed_harnesses_are_probed_for_their_version() {
        let probed = installed_versions(&HarnessRegistry::builtin(), &TwoInstalled);
        assert_eq!(
            probed,
            vec![
                (
                    "claude".to_string(),
                    Some("2.1.355 (Claude Code)".to_string())
                ),
                ("pi".to_string(), None),
            ]
        );
    }
}
