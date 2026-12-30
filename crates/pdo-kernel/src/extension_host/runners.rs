//! The Runners an extension provides (API 0.41): the provider the core asks
//! for the Affectation of every Run, and the port through which an
//! extension's [`Host::runner_lost`](pdo_extension_api::Host::runner_lost)
//! and [`Host::runner_place_freed`](pdo_extension_api::Host::runner_place_freed)
//! (API 0.46) reach the Runs, and through which
//! [`Host::runner_capacity_changed`](pdo_extension_api::Host::runner_capacity_changed)
//! reaches `/ws`.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use pdo_extension_api::{
    DrainRefusal, DrainRequest, DrainingRunner, NodeRelaunch, NodeRelaunching, RunnerId,
    RunnerProvider, SetAsideRefusal, SetAsideRequest, SettingAside, RELAUNCH_REFUSED,
    SET_ASIDE_FAILED,
};

use super::host_of::ExtensionHostOf;
use super::Extensions;

/// The announcement on `/ws` that the Capacité of the provided Runners
/// changed: the status bar reads `GET /sessions` again.
pub(super) const RUNNER_CAPACITY_CHANGED: &str = "runner_capacity_changed";

impl ExtensionHostOf {
    /// Announce [`RUNNER_CAPACITY_CHANGED`], as an announcement of the core
    /// (every extension sees it too). Nothing once the daemon stopped.
    pub(super) fn capacity_changed(&self) {
        if let Some(registry) = self.registry.upgrade() {
            Extensions { registry }
                .broadcast(serde_json::json!({ "type": RUNNER_CAPACITY_CHANGED }));
        }
    }
}

/// What learns what a provider signals about its Runners (a port: the run
/// context in the daemon).
pub trait RunnerSignals: Send + Sync {
    /// A provided Runner is lost.
    fn lost(&self, runner: &RunnerId, detail: &str);
    /// A place on a provided Runner may have freed.
    fn place_freed(&self);
    /// Set a Run aside (ADR-0133). Refused by default.
    fn set_aside(&self, request: SetAsideRequest) -> SettingAside {
        let _ = request;
        not_wired()
    }
    /// Drain a provided Runner (ADR-0133). Refused by default.
    fn drain(&self, request: DrainRequest) -> DrainingRunner {
        let _ = request;
        not_wired_drain()
    }
    /// Relaunch a node interrupted with its Runner (ADR-0133). Refused by
    /// default.
    fn relaunch(&self, request: NodeRelaunch) -> NodeRelaunching {
        let _ = request;
        not_wired_relaunch()
    }
}

/// Why no Runner of `provider` gives a Sandbox
/// ([`RunnerProvider::no_sandbox`]), trimmed; `None` when it says nothing, a
/// blank text, and when it panics (with a warning).
pub fn no_sandbox(provider: &dyn RunnerProvider) -> Option<String> {
    catch_unwind(AssertUnwindSafe(|| provider.no_sandbox()))
        .unwrap_or_else(|_| {
            tracing::warn!("the Runner provider panicked saying whether it gives a Sandbox");
            None
        })
        .map(|why| why.trim().trim_end_matches('.').to_string())
        .filter(|why| !why.is_empty())
}

/// Whether the embedded Runner takes Runs, as `provider` says it
/// ([`RunnerProvider::embedded_takes_runs`]); a panic is no (with a warning):
/// nothing lands there on a doubt.
pub fn embedded_takes_runs(provider: &dyn RunnerProvider) -> bool {
    catch_unwind(AssertUnwindSafe(|| provider.embedded_takes_runs())).unwrap_or_else(|_| {
        tracing::warn!(
            "the Runner provider panicked saying whether the embedded Runner takes Runs"
        );
        false
    })
}

/// The refusal of a Drain before the daemon wired its Runs.
pub(super) fn not_wired_drain() -> DrainingRunner {
    Box::pin(std::future::ready(Err(DrainRefusal::new(
        "the daemon is starting or stopping: no Runner is drained",
    ))))
}

/// The refusal of a relaunch before the daemon wired its Runs.
pub(super) fn not_wired_relaunch() -> NodeRelaunching {
    Box::pin(std::future::ready(Err(SetAsideRefusal::new(
        RELAUNCH_REFUSED,
        "the daemon is starting or stopping: no node is relaunched",
    ))))
}

/// The refusal of a Mise de côté before the daemon wired its Runs.
pub(super) fn not_wired() -> SettingAside {
    Box::pin(std::future::ready(Err(SetAsideRefusal::new(
        SET_ASIDE_FAILED,
        "the daemon is starting or stopping: nothing is set aside",
    ))))
}

impl Extensions {
    /// The Runner provider of the first registered extension that has one.
    /// A panicking extension provides none.
    pub(super) fn first_runner_provider(&self) -> Option<Arc<dyn RunnerProvider>> {
        for r in self.registry.snapshot().iter() {
            match catch_unwind(AssertUnwindSafe(|| r.extension.runner_provider())) {
                Ok(Some(provider)) => {
                    tracing::info!("extension `{}` provides the Runners", r.manifest.id);
                    return Some(provider);
                }
                Ok(None) => {}
                Err(_) => tracing::warn!(
                    "extension `{}` panicked in runner_provider; it provides none",
                    r.manifest.id
                ),
            }
        }
        None
    }

    /// Plug in what learns that a Runner is lost or that a place freed, once
    /// the daemon wired its contexts. Until then a `Host::runner_lost` is
    /// only logged, a `Host::runner_place_freed` ignored (the daemon walks
    /// the waiting Runs at its start anyway).
    pub fn serve_runner_signals(&self, losses: Arc<dyn RunnerSignals>) {
        if self.registry.runner_signals.set(losses).is_err() {
            tracing::warn!("the Runner signals were plugged twice; the second is ignored");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use pdo_extension_api::{
        Assignment, AssignmentRequest, Extension, FrameLink, FrameSink, Manifest,
    };

    use super::*;
    use crate::event_bus::EventBus;
    use crate::extension_host::ExtensionHost;

    struct Provider;
    impl RunnerProvider for Provider {
        fn assign(&self, _request: &AssignmentRequest) -> Assignment {
            Assignment::Runner(RunnerId::new("r1"))
        }
        fn open_link(
            &self,
            _runner: &RunnerId,
            _inbound: Arc<dyn FrameSink>,
        ) -> Result<Box<dyn FrameLink>, String> {
            Err("none".into())
        }
    }

    struct Providing(&'static str);
    impl Extension for Providing {
        fn manifest(&self) -> Manifest {
            Manifest::new(self.0, self.0, "0.0.0")
        }
        fn runner_provider(&self) -> Option<Arc<dyn RunnerProvider>> {
            Some(Arc::new(Provider))
        }
    }

    struct Panicking;
    impl Extension for Panicking {
        fn manifest(&self) -> Manifest {
            Manifest::new("panicking", "Panicking", "0.0.0")
        }
        fn runner_provider(&self) -> Option<Arc<dyn RunnerProvider>> {
            panic!("no provider")
        }
    }

    #[derive(Default)]
    struct Losses(Mutex<Vec<String>>);
    impl RunnerSignals for Losses {
        fn lost(&self, runner: &RunnerId, detail: &str) {
            self.0.lock().unwrap().push(format!("{runner}: {detail}"));
        }
        fn place_freed(&self) {
            self.0.lock().unwrap().push("a place freed".into());
        }
    }

    #[test]
    fn the_first_extension_providing_runners_answers_and_a_panic_provides_none() {
        let none = Extensions::register(vec![Box::new(Panicking)]).unwrap();
        assert!(none.runner_provider().is_none());
        let some =
            Extensions::register(vec![Box::new(Panicking), Box::new(Providing("a"))]).unwrap();
        let provider = some.runner_provider().expect("a provider");
        assert_eq!(
            provider.assign(&AssignmentRequest::new("run")),
            Assignment::Runner(RunnerId::new("r1"))
        );
    }

    #[test]
    fn a_runner_lost_reaches_the_runs_once_plugged() {
        let extensions = Extensions::register(vec![Box::new(Providing("a"))]).unwrap();
        let host = extensions.host_of("a");
        host.runner_lost(&RunnerId::new("r1"), "before the daemon wired its contexts");
        let losses = Arc::new(Losses::default());
        extensions.serve_runner_signals(losses.clone());
        host.runner_lost(&RunnerId::new("r1"), "its process died");
        assert_eq!(*losses.0.lock().unwrap(), vec!["r1: its process died"]);
    }

    #[test]
    fn a_provider_says_why_it_gives_no_sandbox_and_a_blank_or_a_panic_says_nothing() {
        struct Says(fn() -> Option<String>);
        impl RunnerProvider for Says {
            fn assign(&self, _request: &AssignmentRequest) -> Assignment {
                Assignment::Embedded
            }
            fn open_link(
                &self,
                _runner: &RunnerId,
                _inbound: Arc<dyn FrameSink>,
            ) -> Result<Box<dyn FrameLink>, String> {
                Err("none".into())
            }
            fn no_sandbox(&self) -> Option<String> {
                (self.0)()
            }
            fn embedded_takes_runs(&self) -> bool {
                (self.0)().is_none()
            }
        }
        assert!(embedded_takes_runs(&Provider), "it does by default");
        assert!(!embedded_takes_runs(&Says(|| Some("off".into()))));
        assert!(!embedded_takes_runs(&Says(|| panic!("no answer"))));
        assert_eq!(no_sandbox(&Provider), None, "nothing by default");
        assert_eq!(
            no_sandbox(&Says(|| Some(" no Runner here gives one. ".into()))).as_deref(),
            Some("no Runner here gives one")
        );
        assert_eq!(no_sandbox(&Says(|| Some("  ".into()))), None);
        assert_eq!(no_sandbox(&Says(|| panic!("no answer"))), None);
    }

    #[tokio::test]
    async fn a_change_of_the_capacity_is_announced_on_the_bus() {
        let extensions = Extensions::register(vec![Box::new(Providing("a"))]).unwrap();
        let bus = Arc::new(crate::event_bus::BroadcastEventBus::new(4));
        let mut ws = bus.subscribe();
        let data_root =
            std::env::temp_dir().join(format!("pdo-kernel-capacity-{}", std::process::id()));
        extensions.start(crate::extension_host::HostServices {
            attributes: Arc::new(crate::attributes::NoAttributes),
            bus,
            data_root: data_root.clone(),
        });
        extensions.host_of("a").runner_capacity_changed();
        assert_eq!(
            ws.recv().await.unwrap(),
            serde_json::json!({ "type": "runner_capacity_changed" })
        );
        let _ = std::fs::remove_dir_all(data_root);
    }

    #[test]
    fn a_place_freed_reaches_the_runs_once_plugged() {
        let extensions = Extensions::register(vec![Box::new(Providing("a"))]).unwrap();
        let host = extensions.host_of("a");
        host.runner_place_freed();
        let signals = Arc::new(Losses::default());
        extensions.serve_runner_signals(signals.clone());
        host.runner_place_freed();
        assert_eq!(*signals.0.lock().unwrap(), vec!["a place freed"]);
    }
}
