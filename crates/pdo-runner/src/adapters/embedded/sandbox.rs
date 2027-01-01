//! The embedded Runner's sandboxes: the Docker container of a sandboxed Run,
//! its staged home, and where the Run's transcripts are.

use std::path::{Path, PathBuf};

use anyhow::Context;
use pdo_sandbox::adapters::host::{host_gid, host_uid, pdo_bin_path, roots_under};
use pdo_sandbox::adapters::{env as sandbox_env, local_runtime, staging};
use pdo_sandbox::application::context::{assemble_context, RunSandbox};
use tracing::warn;

use super::EmbeddedRunner;
use crate::application::sandboxes::{
    HarnessStores, MirrorRequest, SandboxPrepError, SandboxRequest, Sandboxes, TranscriptLocations,
};
use crate::application::BoxFuture;

impl Sandboxes for EmbeddedRunner {
    /// `Some(dir)` override → `(dir, dir/.pdo/sandbox)`; else the real `$HOME`.
    fn home_roots(&self) -> anyhow::Result<(PathBuf, PathBuf)> {
        if let Some(home) = &self.options.sandbox_home_override {
            return Ok(roots_under(home));
        }
        pdo_sandbox::adapters::host::default_roots_from_env()
            .context("HOME is not set; cannot resolve the sandbox staging root")
    }

    fn host_home(&self) -> PathBuf {
        self.options
            .sandbox_home_override
            .clone()
            .or_else(|| pdo_sandbox::adapters::host::default_roots_from_env().map(|(home, _)| home))
            .unwrap_or_default()
    }

    /// Fails (loud) when `$HOME` is unset, the current exe path can't be
    /// resolved, or the Run's **frozen** staging-profile selection cannot be
    /// resolved (#432) — a sandboxed Run must never fall back to a
    /// half-configured container, silently.
    fn prepare_sandbox(
        &self,
        request: SandboxRequest,
        for_nodes: bool,
    ) -> BoxFuture<'_, Result<(), SandboxPrepError>> {
        Box::pin(async move {
            let ctx = self
                .sandbox_context(request)
                .await
                .map_err(SandboxPrepError::Unresolvable)?;
            let runtime = local_runtime(self.options.docker_cmd_override.as_deref());
            // `ensure_ready` may `docker build`: off the async threads.
            tokio::task::spawn_blocking(move || {
                runtime.ensure_ready(&ctx)?;
                if for_nodes {
                    // First: it answers at once, the other may wait for its timeout.
                    runtime.check_pdo_starts(&ctx)?;
                    runtime.check_daemon_reachable(&ctx)?;
                }
                Ok(())
            })
            .await
            .unwrap_or_else(|je| Err(anyhow::anyhow!("sandbox ensure_ready panicked: {je}")))
            .map_err(SandboxPrepError::NotReady)
        })
    }
    fn stage_harness_set(
        &self,
        run_id: &str,
        harness: &str,
        trusted_root: &Path,
    ) -> anyhow::Result<Vec<(String, String)>> {
        let (home_root, sandbox_root) = self.home_roots()?;
        let fill = staging::fill_staging_set(
            &home_root,
            &sandbox_root,
            run_id,
            harness,
            Some(trusted_root),
        )
        .with_context(|| format!("failed to stage the `{harness}` set for run {run_id}"))?;
        Ok(fill.env())
    }

    fn binary_in_sandbox(&self, run_id: &str, binary: &str) -> BoxFuture<'_, anyhow::Result<bool>> {
        let docker_bin = self.docker_bin().to_string();
        let (rid, binary) = (run_id.to_string(), binary.to_string());
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                local_runtime(Some(&docker_bin)).binary_present(
                    &rid,
                    host_uid(),
                    host_gid(),
                    &binary,
                )
            })
            .await
            .unwrap_or_else(|je| Err(anyhow::anyhow!("binary probe panicked: {je}")))
        })
    }

    /// Fire-and-forget: the terminal transition must not depend on this merge
    /// (ADR-0023). Idempotent, so a second terminal event or the later cleanup
    /// merge is safe.
    fn merge_back_transcripts(&self, run_id: &str) {
        let (home_root, sandbox_root) = match self.home_roots() {
            Ok(r) => r,
            Err(e) => {
                warn!("merge_back: cannot resolve roots for run {run_id}: {e:#}");
                return;
            }
        };
        let rid = run_id.to_string();
        tokio::task::spawn_blocking(move || {
            if let Err(e) = staging::merge_back(&home_root, &sandbox_root, &rid) {
                warn!("sandbox merge_back for run {rid} failed (best-effort): {e:#}");
            }
        });
    }

    fn cleanup_sandbox(&self, run_id: &str) {
        match self.home_roots() {
            Ok((home_root, sandbox_root)) => {
                local_runtime(Some(self.docker_bin())).cleanup(&home_root, &sandbox_root, run_id)
            }
            Err(e) => {
                warn!("cleanup_run: cannot merge/purge sandbox staging for run {run_id}: {e:#}")
            }
        }
    }

    fn remove_container(&self, run_id: &str) {
        let docker_bin = self.docker_bin().to_string();
        let rid = run_id.to_string();
        tokio::task::spawn_blocking(move || {
            if let Err(e) = local_runtime(Some(&docker_bin)).remove_container(&rid) {
                warn!(
                    "Run {rid}: failed to remove the abandoned sandbox container (best-effort): {e:#}"
                );
            }
        });
    }

    fn stop_container(&self, run_id: &str) -> BoxFuture<'_, ()> {
        let docker_bin = self.docker_bin().to_string();
        let rid = run_id.to_string();
        Box::pin(async move {
            let stopped = tokio::task::spawn_blocking({
                let rid = rid.clone();
                move || local_runtime(Some(&docker_bin)).stop_container(&rid)
            })
            .await
            .unwrap_or_else(|je| Err(anyhow::anyhow!("docker stop panicked: {je}")));
            if let Err(e) = stopped {
                warn!("Run {rid}: its sandbox container was not stopped (best-effort): {e:#}");
            }
        })
    }

    /// HOME absent degrades to the host root (logged), never a failure: a
    /// sweep or a read must not abort on it.
    fn transcript_locations(&self, run_id: &str, sandboxed: bool) -> TranscriptLocations {
        let (home_root, sandbox_root) = self.home_roots().unwrap_or_else(|e| {
            warn!("cannot resolve sandbox home roots, reading run {run_id} as host ({e:#})");
            let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
            let sandbox = home.join(".pdo").join("sandbox");
            (home, sandbox)
        });
        TranscriptLocations::live(
            staging::stores::transcripts_root(sandboxed, run_id, &home_root, &sandbox_root),
            HarnessStores::for_run(sandboxed, run_id, &home_root, &sandbox_root),
        )
    }

    /// The sessions of the embedded Runner write on the daemon's disk: their
    /// conversations are copied from where they are now (the staged home of
    /// a live sandboxed Run, the host stores).
    fn mirror_conversations(&self, request: &MirrorRequest) -> anyhow::Result<usize> {
        let live = self.transcript_locations(&request.run_id, request.sandboxed);
        super::mirror::copy(&live, request)
    }

    fn seal_mirror(&self, run_id: &str) {
        super::mirror::seal(run_id);
    }
}

impl EmbeddedRunner {
    /// The container's context: the Run's frozen choice and the host facts.
    async fn sandbox_context(
        &self,
        request: SandboxRequest,
    ) -> anyhow::Result<pdo_sandbox::application::context::SandboxContext> {
        let (home_root, sandbox_root) = self.home_roots()?;
        let private_dir = self.private_dir(&request.frozen.run_id)?;
        let run = RunSandbox {
            mode: request.mode,
            frozen: request.frozen,
            repo_root: request.repo_root,
            run_worktree: request.run_worktree,
            daemon_port: self.options.daemon_port,
            home_root,
            sandbox_root,
            uid: host_uid(),
            gid: host_gid(),
            pdo_bin: match &self.options.pdo_bin_override {
                Some(pdo) => pdo.clone(),
                None => pdo_bin_path()?,
            },
            writable_secondary_gitdirs: request.writable_secondary_gitdirs,
            private_dir,
            env_image_source: sandbox_env::env_image_source(),
            env_dockerfile: sandbox_env::env_dockerfile_path(),
        };
        assemble_context(self.profiles.as_ref(), run).await
    }
}
