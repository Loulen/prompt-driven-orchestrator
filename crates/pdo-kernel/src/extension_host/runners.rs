//! The Runners an extension provides (API 0.38): the provider the core asks
//! for the Affectation of every Run, and the port through which an
//! extension's [`Host::runner_lost`](pdo_extension_api::Host::runner_lost)
//! reaches the Runs.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use pdo_extension_api::{RunnerId, RunnerProvider};

use super::Extensions;

/// What learns that a provided Runner is lost (a port: the run context in
/// the daemon).
pub trait RunnerLosses: Send + Sync {
    fn lost(&self, runner: &RunnerId, detail: &str);
}

impl Extensions {
    /// The Runner provider of the first registered extension that has one.
    /// A panicking extension provides none.
    pub(super) fn first_runner_provider(&self) -> Option<Arc<dyn RunnerProvider>> {
        for r in &self.registry.registered {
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

    /// Plug in what learns that a Runner is lost, once the daemon wired its
    /// contexts. Until then a `Host::runner_lost` is only logged.
    pub fn serve_runner_losses(&self, losses: Arc<dyn RunnerLosses>) {
        if self.registry.runner_losses.set(losses).is_err() {
            tracing::warn!("the Runner losses were plugged twice; the second is ignored");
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
    impl RunnerLosses for Losses {
        fn lost(&self, runner: &RunnerId, detail: &str) {
            self.0.lock().unwrap().push(format!("{runner}: {detail}"));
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
        extensions.serve_runner_losses(losses.clone());
        host.runner_lost(&RunnerId::new("r1"), "its process died");
        assert_eq!(*losses.0.lock().unwrap(), vec!["r1: its process died"]);
    }
}
