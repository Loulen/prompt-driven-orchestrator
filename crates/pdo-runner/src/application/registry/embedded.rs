//! What the provider says of the embedded Runner (contract 1.9): whether it
//! takes Runs, why it gives no Sandbox; and the refusal of a Run that only it
//! could take while it takes none.

use pdo_extension_api::{
    Assignment, AssignmentRefusal, AssignmentRequest, RunnerId, RunnerProvider,
};
use pdo_kernel::extension_host::{embedded_takes_runs, no_sandbox};
use tracing::warn;

use super::{CannotHost, Placed, RunnerRegistry};

/// The `refusal.code` of a Run no provided Runner can host while the embedded
/// one takes none.
pub const NOT_HOSTED: &str = "not_hosted";

impl RunnerRegistry {
    /// Why no Runner gives a Sandbox now, as the provider says it
    /// ([`RunnerProvider::no_sandbox`](pdo_extension_api::RunnerProvider::no_sandbox));
    /// `None` without a provider.
    pub fn no_sandbox(&self) -> Option<String> {
        self.connector.as_ref()?;
        no_sandbox(self.provider.as_deref()?)
    }

    /// Whether the embedded Runner takes Runs: always without a provider.
    pub(super) fn embedded_takes_runs(&self) -> bool {
        match (&self.provider, &self.connector) {
            (Some(provider), Some(_)) => embedded_takes_runs(provider.as_ref()),
            _ => true,
        }
    }

    /// Where `provider` says the Run of `request` runs. A provider that
    /// panics: the embedded Runner; while it takes no Run, the Run waits.
    pub(super) fn answer_of(
        &self,
        provider: &dyn RunnerProvider,
        request: &AssignmentRequest,
    ) -> Assignment {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| provider.assign(request)))
            .unwrap_or_else(|_| {
                warn!(
                    "the Runner provider panicked assigning run {}",
                    request.run_id
                );
                if self.embedded_takes_runs() {
                    Assignment::Embedded
                } else {
                    Assignment::Wait
                }
            })
    }

    /// The refusal of a Run `runner` cannot host, `cannot` saying why; `None`
    /// while the embedded Runner takes Runs: it takes this one.
    pub(super) fn refused_unhosted(
        &self,
        runner: &RunnerId,
        cannot: &CannotHost,
    ) -> Option<Placed> {
        if self.embedded_takes_runs() {
            return None;
        }
        Some(Placed::Refused(
            AssignmentRefusal::new(
                NOT_HOSTED,
                format!(
                    "Runner {} cannot host this Run: {}.",
                    self.name_of(runner),
                    cannot.why
                ),
            )
            .with_remedy(if cannot.too_old {
                "Update the pdo of that Runner."
            } else {
                "Give the repository an `origin` remote that the Runners reach."
            }),
        ))
    }
}
