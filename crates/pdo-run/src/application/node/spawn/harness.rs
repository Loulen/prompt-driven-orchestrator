//! The harness a node launches on, as a descriptor: resolved against the
//! floor and the disk tier, its binary present (on the host, or in the
//! sandbox image), its staging set filled into a sandboxed Run.

use tracing::warn;

use super::interrupts::*;
use super::warnings::*;
use super::*;
use pdo_pipeline::domain::pipeline;

/// Why a node cannot launch on the harness it resolves to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessRefusal {
    /// The `reason_code` of the interruption a spawn records for it; `None`
    /// when it records none (an unknown harness).
    code: Option<&'static str>,
    /// The cause, as that interruption records it.
    cause: String,
    /// The refusal, naming the node.
    pub reason: String,
}

impl HarnessRefusal {
    /// Interrupt the spawn it refuses, before it starts.
    pub(super) async fn interrupt(
        self,
        deps: SpawnDeps<'_>,
        spawn_ctx: &SpawnContext<'_>,
        node: &pipeline::NodeDef,
        iter: i64,
    ) -> SpawnOutcome {
        if let Some(code) = self.code {
            interrupt_spawn_before_start_with_code(
                deps,
                spawn_ctx.repo_root,
                spawn_ctx.run_id,
                &node.id,
                iter,
                None,
                code,
                &self.cause,
            )
            .await;
        }
        SpawnOutcome::Failed {
            reason: self.reason,
        }
    }
}

/// The descriptor of `harness`, the one `node` resolves to, and the env of its
/// staging set; why the node cannot launch on it otherwise.
pub(super) async fn prepare(
    deps: SpawnDeps<'_>,
    spawn_ctx: &SpawnContext<'_>,
    node: &pipeline::NodeDef,
    harness: &str,
    run_sandboxed: bool,
) -> Result<
    (
        pdo_harness::registry::HarnessDescriptor,
        Vec<(String, String)>,
    ),
    HarnessRefusal,
> {
    let run_id = spawn_ctx.run_id;
    // #553: resolve against the embedded floor MERGED with the user's disk
    // descriptor tier (`~/.pdo/harnesses/`), so a harness declared in data
    // launches without a rebuild. The registry reads a root we hand it — it
    // never touches `$HOME` itself.
    let registry = pdo_harness::adapters::descriptor_file::load(&spawn_home_root(&deps));
    let Some(d) = registry.resolve(harness) else {
        let reason = format!("node {}: unknown harness '{harness}'", node.id);
        return Err(HarnessRefusal {
            code: None,
            cause: reason.clone(),
            reason,
        });
    };
    // #708 / ADR-0063 §3: the env of the resolved harness's staging set, forwarded on
    // the `docker exec` of a sandboxed node. Empty on the host path and for a harness
    // whose set declares none (`claude`).
    let mut set_env: Vec<(String, String)> = Vec::new();
    if run_sandboxed {
        // #553 / ADR-0063: a sandboxed Run whose node runs on a harness
        // with no staging set holds only by the profile's image and
        // its `$HOME` exceptions — say it once, visibly. A harness WITH
        // a set gets it filled below, at this very spawn (#708).
        warn_missing_staging_set_once(run_id, harness);
        // ADR-0063 §5: the binary must exist IN THE CONTAINER — the host's PATH says
        // nothing about the profile's image. A `which` at spawn, never a version
        // check; absent ⇒ said once per Run, node `Interrupted` with that reason
        // (ADR-0049), nothing created. A probe that could not answer (docker itself
        // failed) is not an absence: warn and let the spawn fail on its own terms.
        match deps.runner.binary_in_sandbox(run_id, &d.binary).await {
            Ok(true) => {}
            Ok(false) => {
                warn_binary_missing_in_image_once(run_id, &d.name, &d.binary);
                let cause = format!(
                    "harness `{}` binary `{}` is absent from the sandbox image; add `{}` \
                     to the profile's image (ADR-0063)",
                    d.name, d.binary, d.binary
                );
                return Err(HarnessRefusal {
                    code: Some(HARNESS_BINARY_MISSING_CODE),
                    reason: format!("node {}: {cause}", node.id),
                    cause,
                });
            }
            Err(e) => {
                warn!(
                    "run {run_id}: node {}: could not probe `{}` in the sandbox container \
                     ({e:#}); spawning anyway",
                    node.id, d.binary
                );
            }
        }
        // ADR-0063 §3: fill the harness's staging set NOW if this Run has not yet —
        // the first node that resolves `pi` copies `.pi/agent`, the second finds
        // the marker, a claude-only Run never copies it. Trust is pre-granted on
        // `repo_root`, the common ancestor of every worktree (claude's fixup).
        match deps.runner.stage_harness_set(
            run_id,
            &d.name,
            crate::application::paths::sandbox_trust_root(spawn_ctx.repo_root, spawn_ctx.run_dir()),
        ) {
            Ok(env) => set_env = env,
            Err(e) => {
                let reason = format!(
                    "node {}: failed to stage the `{}` set into the sandbox: {e:#}",
                    node.id, d.name
                );
                return Err(HarnessRefusal {
                    code: Some("spawn_aborted"),
                    cause: reason.clone(),
                    reason,
                });
            }
        }
    } else if !deps.runner.harness_binary_available(run_id, &d.binary) {
        // As a sandbox image without it: the node is interrupted under its
        // own code, the cause visible, never a Run left `running` with no
        // node and no cause (CORE-399).
        // The provided Runner's wording, naming the embedded one (ADR-0055:
        // the PATH probed is the user's interactive one, not the service's).
        let reason = format!(
            "node {}: {}",
            node.id,
            pdo_runner::domain::harness_missing::harness_missing_reason(
                &d.name,
                &d.binary,
                pdo_runner::adapters::embedded::EMBEDDED_RUNNER,
                &deps.runner.harness_probe_path(),
            )
        );
        return Err(HarnessRefusal {
            code: Some(HARNESS_BINARY_MISSING_CODE),
            cause: reason.clone(),
            reason,
        });
    }

    Ok((d, set_env))
}
