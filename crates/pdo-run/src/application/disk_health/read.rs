//! `GET /disk/health`: statvfs of each filesystem that holds a root of Runs,
//! at each request, and the footprints of the last background measurement.
//! The request never walks a tree.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::warn;

use super::{DiskFilesystem, DiskHealth, RunFootprint};
use crate::adapters::disk_probe::{probe_filesystem, FsUsage};
use crate::application::paths::{effective_repo_of, effective_repo_shown};
use crate::domain::disk_health::{one_decimal, sort_heaviest_first, DiskLevel, DiskThresholds};
use crate::domain::run_summary::RunSummary;
use crate::domain::state::RunStatus;
use crate::Runs;

/// What only an administrator may see: the one who may update the instance
/// settings (the extensions decide who that is; without one, everyone).
fn see_the_figures() -> Operation {
    Operation::new(ResourceKind::InstanceSettings, Verb::Update)
}

impl Runs {
    /// The *Santé du disque* as `actor` may see it, under `thresholds` (read
    /// from the daemon's environment by the route).
    pub async fn read_disk_health(&self, actor: &Actor, thresholds: DiskThresholds) -> DiskHealth {
        let summaries: Vec<RunSummary> = match self.store.summaries().await {
            Ok(summaries) => summaries
                .into_iter()
                .filter(|s| s.status != RunStatus::Archived)
                .collect(),
            Err(e) => {
                warn!("disk health: cannot list the Runs: {e}");
                Vec::new()
            }
        };
        let roots = self.run_roots(&summaries);
        let filesystems: Vec<DiskFilesystem> = tokio::task::spawn_blocking(move || probe(&roots))
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|fs| DiskFilesystem {
                level: DiskLevel::of(fs.used_pct, thresholds),
                mount: fs.mount.to_string_lossy().into_owned(),
                total_bytes: fs.total_bytes,
                available_bytes: fs.available_bytes,
                used_pct: one_decimal(fs.used_pct),
            })
            .collect();
        let level = DiskLevel::worst(filesystems.iter().map(|fs| fs.level));
        let snapshot = self.disk_snapshot();
        let measured_at = snapshot.as_ref().map(|s| s.measured_at.clone());

        if !self.sees_the_figures(actor).await {
            return DiskHealth {
                level,
                thresholds,
                filesystems: None,
                runs: None,
                measured_at,
            };
        }

        let mut runs = Vec::new();
        if let Some(snapshot) = &snapshot {
            let mut readable = self.readable(actor);
            for summary in summaries {
                let Some(footprint) = snapshot.by_run.get(&summary.run_id) else {
                    continue; // started after the measurement: the next one counts it
                };
                if !readable.keeps(&summary).await {
                    continue;
                }
                let effective_repo =
                    effective_repo_shown(self, summary.no_repo, summary.target_repo.as_deref());
                runs.push(RunFootprint {
                    run_id: summary.run_id,
                    pipeline_name: summary.pipeline_name,
                    status: summary.status,
                    effective_repo,
                    footprint_bytes: footprint.footprint_bytes,
                    build_cache_bytes: footprint.build_cache_bytes,
                });
            }
        }
        sort_heaviest_first(&mut runs, |r| (r.footprint_bytes, r.run_id.as_str()));

        DiskHealth {
            level,
            thresholds,
            filesystems: Some(filesystems),
            runs: Some(runs),
            measured_at,
        }
    }

    /// Whether `actor` may see the figures. A question, like `POST
    /// /authorize`: nothing is recorded nor announced to the extensions, and
    /// a refusal is not logged (the UI asks every minute).
    async fn sees_the_figures(&self, actor: &Actor) -> bool {
        let host = self.extensions();
        if host.allows_everything() {
            return true;
        }
        let operation = self.scoped(see_the_figures()).await;
        host.authorize(actor, &operation).is_allowed()
    }

    /// The roots of Runs: the daemon's, then each non-archived Run's
    /// repository's, each its `.pdo/runs` (the repository itself while that
    /// does not exist yet); a Run whose folder the Racine des Runs put
    /// elsewhere (CORE-383), or a Run sans dépôt, adds the folder holding it.
    fn run_roots(&self, summaries: &[RunSummary]) -> Vec<PathBuf> {
        let mut seen = BTreeSet::new();
        let mut roots = Vec::new();
        let repos = std::iter::once(self.repo_root.clone()).chain(
            summaries
                .iter()
                .filter(|s| !s.no_repo)
                .map(|s| effective_repo_of(self, s.target_repo.as_deref())),
        );
        for repo in repos {
            if seen.insert(repo.clone()) {
                roots.push(root_of(&repo));
            }
        }
        let elsewhere = summaries
            .iter()
            .filter(|s| s.run_dir.is_some())
            .filter_map(|s| {
                let dir = crate::application::paths::run_dir_of_summary(self, s);
                dir.parent().map(Path::to_path_buf)
            });
        for holder in elsewhere {
            if seen.insert(holder.clone()) {
                roots.push(holder);
            }
        }
        roots
    }
}

fn root_of(repo: &Path) -> PathBuf {
    let runs = repo.join(".pdo").join("runs");
    if runs.is_dir() {
        runs
    } else {
        repo.to_path_buf()
    }
}

/// One usage per distinct filesystem among `roots`, by mount point; a root
/// that cannot be read is left out.
fn probe(roots: &[PathBuf]) -> Vec<FsUsage> {
    let mut devices = HashSet::new();
    let mut usages: Vec<FsUsage> = roots
        .iter()
        .filter_map(|root| probe_filesystem(root).ok())
        .filter(|fs| devices.insert(fs.device))
        .collect();
    usages.sort_by(|a, b| a.mount.cmp(&b.mount));
    usages
}
