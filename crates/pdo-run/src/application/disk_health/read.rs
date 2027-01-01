//! `GET /disk/health`: statvfs of each filesystem that holds a root of Runs,
//! at each request, and the footprints of the last background measurement;
//! then the last report of each provided Runner. The request never walks a
//! tree, nor waits on a Runner.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::warn;

use pdo_runner::adapters::embedded::EMBEDDED_RUNNER;
use pdo_runner::application::ProvidedDisk;

use super::{DiskFilesystem, DiskHealth, RunFootprint, RunnerDiskHealth};
use crate::application::paths::{effective_repo_of, effective_repo_shown};
use crate::domain::disk_health::{
    one_decimal, sort_heaviest_first, DiskLevel, DiskThresholds, Footprint,
};
use crate::domain::run_summary::RunSummary;
use crate::domain::session_run::scope::Sessions;
use crate::Runs;
use pdo_runner::adapters::disk::{probe_filesystem, FsUsage};

/// What only an administrator may see: the one who may update the instance
/// settings (the extensions decide who that is; without one, everyone).
fn see_the_figures() -> Operation {
    Operation::new(ResourceKind::InstanceSettings, Verb::Update)
}

impl Runs {
    /// The *Santé du disque* as `actor` may see it, under `thresholds` (read
    /// from the daemon's environment by the route): the daemon's disk (the
    /// embedded Runner's), then each provided Runner's last report. The level
    /// is the worst of them all.
    pub async fn read_disk_health(&self, actor: &Actor, thresholds: DiskThresholds) -> DiskHealth {
        let summaries: Vec<RunSummary> = match self.store.summaries(Sessions::Shown).await {
            Ok(summaries) => summaries
                .into_iter()
                .filter(|s| crate::application::archive::queue::holds_disk(self, s))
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
        let provided: Vec<(ProvidedDisk, Vec<DiskFilesystem>)> = self
            .runners()
            .provided_disks()
            .into_iter()
            .map(|disk| {
                let filesystems = provided_filesystems(&disk, thresholds);
                (disk, filesystems)
            })
            .collect();
        let level = global_level(
            &filesystems,
            provided.iter().map(|(disk, fs)| (disk.lost, fs.as_slice())),
        );
        let snapshot = self.disk_snapshot();
        let measured_at = snapshot.as_ref().map(|s| s.measured_at.clone());

        if !self.sees_the_figures(actor).await {
            return DiskHealth {
                level,
                thresholds,
                filesystems: None,
                runs: None,
                measured_at,
                runners: None,
            };
        }

        let mut readable = Vec::new();
        let mut filter = self.readable(actor);
        for summary in summaries {
            if filter.keeps(&summary).await {
                readable.push(summary);
            }
        }
        let empty = HashMap::new();
        let runs = self.footprints(&readable, snapshot.as_ref().map_or(&empty, |s| &s.by_run));
        let mut runners = vec![RunnerDiskHealth {
            runner: EMBEDDED_RUNNER.to_string(),
            embedded: true,
            lost: false,
            level: DiskLevel::worst(filesystems.iter().map(|fs| fs.level)),
            filesystems: filesystems.clone(),
            runs: runs.clone(),
            measured_at: measured_at.clone(),
            age_secs: Some(0),
        }];
        for (disk, filesystems) in provided {
            let by_run: HashMap<String, Footprint> = disk
                .report
                .iter()
                .flat_map(|r| &r.runs)
                .map(|r| (r.run_id.clone(), r.footprint))
                .collect();
            runners.push(RunnerDiskHealth {
                runner: disk.runner,
                embedded: false,
                lost: disk.lost,
                level: DiskLevel::worst(filesystems.iter().map(|fs| fs.level)),
                filesystems,
                runs: self.footprints(&readable, &by_run),
                measured_at: disk.report.and_then(|r| r.measured_at),
                age_secs: disk.age.map(|age| age.as_secs()),
            });
        }

        DiskHealth {
            level,
            thresholds,
            filesystems: Some(filesystems),
            runs: Some(runs),
            measured_at,
            runners: Some(runners),
        }
    }

    /// The footprint of each of `summaries` that `by_run` measured, heaviest
    /// first; a Run started after the measurement is left out (the next one
    /// counts it).
    fn footprints(
        &self,
        summaries: &[RunSummary],
        by_run: &HashMap<String, Footprint>,
    ) -> Vec<RunFootprint> {
        let mut runs: Vec<RunFootprint> = summaries
            .iter()
            .filter_map(|summary| {
                let footprint = by_run.get(&summary.run_id)?;
                Some(RunFootprint {
                    run_id: summary.run_id.clone(),
                    pipeline_name: summary.pipeline_name.clone(),
                    status: summary.status.clone(),
                    effective_repo: effective_repo_shown(
                        self,
                        summary.no_repo,
                        summary.target_repo.as_deref(),
                    ),
                    footprint_bytes: footprint.footprint_bytes,
                    build_cache_bytes: footprint.build_cache_bytes,
                })
            })
            .collect();
        sort_heaviest_first(&mut runs, |r| (r.footprint_bytes, r.run_id.as_str()));
        runs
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

/// A provided Runner's filesystems, at the daemon's thresholds.
fn provided_filesystems(disk: &ProvidedDisk, thresholds: DiskThresholds) -> Vec<DiskFilesystem> {
    disk.report
        .iter()
        .flat_map(|r| &r.filesystems)
        .map(|fs| {
            let used_pct = fs.used_pct();
            DiskFilesystem {
                mount: fs.mount.clone(),
                total_bytes: fs.total_bytes,
                available_bytes: fs.available_bytes,
                used_pct: one_decimal(used_pct),
                level: DiskLevel::of(used_pct, thresholds),
            }
        })
        .collect()
}

/// The level of the whole: the worst of the daemon's filesystems and of each
/// provided Runner's. A lost Runner's last report says nothing of a disk still
/// in use: it is shown, it never holds the level.
fn global_level<'a>(
    own: &[DiskFilesystem],
    provided: impl Iterator<Item = (bool, &'a [DiskFilesystem])>,
) -> DiskLevel {
    let others = provided.filter(|(lost, _)| !lost).flat_map(|(_, fs)| fs);
    DiskLevel::worst(own.iter().chain(others).map(|fs| fs.level))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fs(level: DiskLevel) -> DiskFilesystem {
        DiskFilesystem {
            mount: "/".into(),
            total_bytes: 1,
            available_bytes: 0,
            used_pct: 0.0,
            level,
        }
    }

    #[test]
    fn the_level_is_the_worst_runner_a_lost_one_aside() {
        let own = [fs(DiskLevel::Ok)];
        let critical = [fs(DiskLevel::Critical)];
        let warn = [fs(DiskLevel::Warn)];
        assert_eq!(
            global_level(
                &own,
                [(false, &warn[..]), (false, &critical[..])].into_iter()
            ),
            DiskLevel::Critical
        );
        assert_eq!(
            global_level(
                &own,
                [(false, &warn[..]), (true, &critical[..])].into_iter()
            ),
            DiskLevel::Warn
        );
        assert_eq!(global_level(&own, std::iter::empty()), DiskLevel::Ok);
    }
}
