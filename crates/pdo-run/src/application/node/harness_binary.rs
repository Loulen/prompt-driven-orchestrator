//! Whether the harness of an agent is where its session runs: asked before a
//! launch, and before a resume (CORE-763), so that neither starts a session
//! that dies at once.

use pdo_harness::registry::HarnessDescriptor;
use pdo_runner::Runner;
use tracing::warn;

/// Why the session of an agent on `harness` cannot run in `run_id`: the binary
/// is absent from the sandbox image of a `sandboxed` Run (ADR-0063 §5: the
/// host's `PATH` says nothing of it), else from the `PATH` of the daemon's
/// machine. `None` when it is there, when the probe itself failed (the launch
/// then fails on its own terms), and on a provided Runner, which checks it.
pub(crate) async fn binary_missing(
    runner: &dyn Runner,
    run_id: &str,
    harness: &HarnessDescriptor,
    sandboxed: bool,
) -> Option<String> {
    let (name, binary) = (&harness.name, &harness.binary);
    if !sandboxed {
        // The provided Runner's wording, naming the embedded one (ADR-0055:
        // the PATH probed is the user's interactive one, not the service's).
        return (!runner.harness_binary_available(run_id, binary)).then(|| {
            pdo_runner::domain::harness_missing::harness_missing_reason(
                name,
                binary,
                pdo_runner::adapters::embedded::EMBEDDED_RUNNER,
                &runner.harness_probe_path(),
            )
        });
    }
    match runner.binary_in_sandbox(run_id, binary).await {
        Ok(true) => None,
        Ok(false) => Some(format!(
            "harness `{name}` binary `{binary}` is absent from the sandbox image; add `{binary}` \
             to the profile's image (ADR-0063)"
        )),
        Err(e) => {
            warn!(
                "run {run_id}: could not probe `{binary}` in the sandbox container ({e:#}); \
                 starting the session anyway"
            );
            None
        }
    }
}
