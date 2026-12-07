//! Changing the version of an installed extension (update, roll back, choose
//! any published version) and purging the data a removed one left.
//!
//! A swap checks the new version first, while the old one still runs: the new
//! executable starts, answers its handshake, and what it declares is compared
//! with what the index announced. Only then does the old process stop, the
//! new one start on the same data folder, and the registry entry change place
//! in one step. A new version that cannot start leaves the previous one running
//! again; the previous version's folder stays on disk, so choosing it later
//! needs no download.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::proxy::RemoteExtension;
use super::refusal::{Refusal, EXECUTABLE_NAME};
use super::release::Declared;
use super::store::{Origin, Record};
use super::supervisor::{ExtensionSupervisor, Launched};
use super::view::{ExtensionState, ExtensionView, KeptData};
use super::wire::{start, stop_process};

/// Where the version to run sits.
pub enum Candidate {
    /// Just downloaded into this folder (the executable is `extension`):
    /// it moves to its version folder once it runs.
    Staged(PathBuf),
    /// Already in its version folder: a version the instance ran before.
    OnDisk,
}

impl ExtensionSupervisor {
    /// Make extension `id` run the version `declared` describes, taken from
    /// the version `tag` of the Source `repo`: the same data folder, no restart of PDO.
    /// Refused, the previous version runs (again) and `Refusal::UpdateRefused`
    /// says why.
    pub async fn switch_version(
        self: &Arc<Self>,
        id: &str,
        candidate: Candidate,
        repo: &str,
        tag: &str,
        declared: &Declared,
    ) -> Result<ExtensionView, Refusal> {
        let _one_at_a_time = self.swaps.lock().await;
        let paths = self.paths()?;
        let old = self
            .entries()
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.record.clone())
            .ok_or_else(|| self.unknown(id))?
            .ok_or(Refusal::Unavailable)?;
        let dir = match &candidate {
            Candidate::Staged(staging) => staging.clone(),
            Candidate::OnDisk => paths.store.version_dir(id, &declared.version),
        };
        let refused = |why: &Refusal| {
            // `Invalid` already says why; its own "the extension is refused"
            // would repeat the sentence's "was refused".
            let why = match why {
                Refusal::Invalid(reason) => reason.clone(),
                other => other.to_string(),
            };
            Refusal::UpdateRefused(format!(
                "{} was refused: {why}. The previous version, {}, was kept.",
                declared.version, old.version
            ))
        };
        // 1. Check the new one while the old one runs.
        let mut launched = self
            .launch(id, &dir.join(EXECUTABLE_NAME), &dir)
            .await
            .map_err(|why| refused(&why))?;
        let checked = self
            .check(&launched.handshake)
            .and_then(|()| declared.check(&launched.handshake, self.product))
            .and_then(|()| match launched.handshake.manifest.id == id {
                true => Ok(()),
                false => Err(Refusal::Invalid(format!(
                    "the executable declares the id `{}`, not `{id}`",
                    launched.handshake.manifest.id
                ))),
            });
        if let Err(why) = checked {
            self.discard(&mut launched).await;
            return Err(refused(&why));
        }
        // 2. Swap: the old one stops (its requests answer the neutral answer
        // meanwhile), the new one starts on the data.
        let Some(generation) = self.release_old(id).await else {
            // Removed since it was read: that gesture answers.
            self.discard(&mut launched).await;
            return Err(self.unknown(id));
        };
        let record = Record {
            id: id.to_string(),
            name: launched.handshake.manifest.name.clone(),
            version: launched.handshake.manifest.version.clone(),
            dir: paths
                .store
                .version_dir(id, &launched.handshake.manifest.version),
            executable: EXECUTABLE_NAME.to_string(),
            origin: Origin::Release {
                repo: repo.to_string(),
                tag: tag.to_string(),
            },
            handshake: Some(launched.handshake.clone()),
        };
        match self.settle(&mut launched, &record, &candidate).await {
            Ok(()) => {
                if self.view(id).is_none() {
                    // Removed meanwhile: that gesture answers.
                    self.discard(&mut launched).await;
                    return Err(self.unknown(id));
                }
                if let Some(entry) = self.entries().iter_mut().find(|e| e.id == id) {
                    entry.origin = record.origin.clone();
                }
                self.finish(id, launched, Some(record));
                Ok(self.view(id).expect("the entry is still there"))
            }
            Err(why) => {
                self.discard(&mut launched).await;
                self.bring_back(&old, generation).await;
                Err(refused(&why))
            }
        }
    }

    /// The old process stops and its entry shows `starting`: its hooks answer
    /// the neutral answer from now on. Returns the entry's new generation,
    /// `None` when the entry is gone.
    async fn release_old(&self, id: &str) -> Option<u64> {
        let (stop, secret, generation) = {
            let mut entries = self.entries();
            let entry = entries.iter_mut().find(|e| e.id == id)?;
            entry.state = ExtensionState::Starting;
            entry.detail = None;
            let secret = entry.target.take().map(|target| target.secret);
            entry.pid = None;
            entry.crashes = None;
            entry.next_try_at = None;
            // The task that watched the old process gives way.
            entry.generation += 1;
            entry.hooks.down();
            (entry.stop.take(), secret, entry.generation)
        };
        self.extensions.announce_changed();
        stop_process(stop).await;
        if let Some(secret) = secret {
            self.host.forget(&secret);
        }
        Some(generation)
    }

    /// Start the new process on the data, put its folder in place, remember
    /// it and swap the registry entry.
    async fn settle(
        &self,
        launched: &mut Launched,
        record: &Record,
        candidate: &Candidate,
    ) -> Result<(), Refusal> {
        let paths = self.paths()?;
        let data_dir = paths.data_root.join(&record.id);
        std::fs::create_dir_all(&data_dir)
            .map_err(|e| Refusal::Disk(format!("cannot create the data folder: {e}")))?;
        start(&launched.target, &mut launched.process, &data_dir).await?;
        if let Candidate::Staged(staging) = candidate {
            let _ = std::fs::remove_dir_all(&record.dir);
            std::fs::rename(staging, &record.dir).map_err(|e| {
                Refusal::Disk(format!(
                    "cannot move the extension to {}: {e}",
                    record.dir.display()
                ))
            })?;
        }
        let before = paths.store.load();
        let mut records = before.clone();
        records.retain(|r| r.id != record.id);
        records.push(record.clone());
        paths
            .store
            .save(&records)
            .map_err(|e| Refusal::Disk(format!("cannot remember the new version: {e}")))?;
        let hooks = self
            .entries()
            .iter()
            .find(|e| e.id == record.id)
            .map(|e| e.hooks.clone())
            .ok_or(Refusal::Unavailable)?;
        let swapped = self
            .extensions
            .replace(Box::new(RemoteExtension::new(&launched.handshake, hooks)));
        match swapped {
            Ok(true) => Ok(()),
            other => {
                let _ = paths.store.save(&before);
                Err(match other {
                    Err(e) => Refusal::Invalid(e.to_string()),
                    _ => Refusal::Unavailable,
                })
            }
        }
    }

    /// The new version could not run: start the previous one again.
    async fn bring_back(self: &Arc<Self>, old: &Record, generation: u64) {
        match self.bring_up(old, Some(generation)).await {
            Ok(Some(launched)) => self.finish(&old.id, launched, None),
            Ok(None) => {}
            Err(refusal) => self.fail(&old.id, refusal.to_string()),
        }
    }

    /// Delete the data folder of an extension that is not installed. Refused
    /// while it is installed (remove it first), for a compiled one, and when
    /// no folder is kept.
    pub fn purge(&self, id: &str) -> Result<KeptData, Refusal> {
        if self.entries().iter().any(|e| e.id == id) {
            return Err(Refusal::StillInstalled(id.to_string()));
        }
        if self.extensions.contains(id) {
            return Err(Refusal::Compiled(id.to_string()));
        }
        let kept = self
            .kept_data(id)
            .ok_or_else(|| Refusal::NoData(id.to_string()))?;
        std::fs::remove_dir_all(&kept.path)
            .map_err(|e| Refusal::Disk(format!("cannot delete {}: {e}", kept.path)))?;
        Ok(kept)
    }

    /// The data folder a removed extension left, with its size; `None` when
    /// `id` is installed or compiled (its data is in use) or has no folder.
    pub fn kept_data(&self, id: &str) -> Option<KeptData> {
        let valid = !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !valid || self.entries().iter().any(|e| e.id == id) || self.extensions.contains(id) {
            return None;
        }
        let dir = self.paths().ok()?.data_root.join(id);
        dir.is_dir().then(|| KeptData {
            path: dir.display().to_string(),
            bytes: size_of(&dir),
        })
    }

    /// The versions of `id` whose executable is still on disk.
    pub fn versions_on_disk(&self, id: &str) -> Vec<String> {
        let Ok(paths) = self.paths() else {
            return Vec::new();
        };
        let Ok(read) = std::fs::read_dir(paths.store.extension_dir(id)) else {
            return Vec::new();
        };
        read.filter_map(Result::ok)
            .filter(|e| e.path().join(EXECUTABLE_NAME).is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect()
    }

    /// Whether installed extension `id` declares the hooks that answer
    /// authorization or identity.
    pub fn answers_rights(&self, id: &str) -> bool {
        self.view(id).is_some_and(|view| view.answers_rights)
    }

    /// Tell the interface that what it shows of the extensions changed.
    pub fn announce_changed(&self) {
        self.extensions.announce_changed();
    }
}

/// The size in bytes of the files under `dir` (links are not followed).
fn size_of(dir: &Path) -> u64 {
    let Ok(read) = std::fs::read_dir(dir) else {
        return 0;
    };
    read.filter_map(Result::ok)
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => size_of(&entry.path()),
            Ok(kind) if kind.is_file() => entry.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_counts_every_file_under_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("a"), "12345").unwrap();
        std::fs::write(dir.path().join("sub/b"), "123").unwrap();
        assert_eq!(size_of(dir.path()), 8);
    }
}
