//! The gestures of the supervisor: install from a file, start again at boot,
//! restart, remove.

use std::path::Path;
use std::sync::Arc;

use pdo_extension_api::channel::{Handshake, HookSet};

use super::proxy::RemoteExtension;
use super::refusal::Refusal;
use super::release::Declared;
use super::store::{copy_dir, Origin, Record};
use super::supervisor::{ExtensionSupervisor, Launched};
use super::view::{ExtensionState, ExtensionView};
use super::wire::{locate, start, stop_process};

impl ExtensionSupervisor {
    /// Install the extension at `path` (its folder, or its executable) from a
    /// file: copy it, start it, check what it declares, register it. Nothing
    /// stays registered or running when it is refused.
    pub async fn install_from_file(
        self: &Arc<Self>,
        path: &Path,
    ) -> Result<ExtensionView, Refusal> {
        let paths = self.paths()?;
        let (source_dir, executable) = locate(path)?;
        let staging = paths
            .store
            .staging_dir()
            .map_err(|e| Refusal::Disk(format!("cannot prepare the install: {e}")))?;
        let origin = Origin::File {
            path: path.display().to_string(),
        };
        let outcome = match copy_dir(&source_dir, &staging) {
            Ok(()) => {
                self.install_staged(origin, &executable, &staging, None)
                    .await
            }
            Err(e) => Err(Refusal::Disk(format!("cannot copy the extension: {e}"))),
        };
        if outcome.is_err() {
            let _ = std::fs::remove_dir_all(&staging);
        }
        outcome
    }

    /// Everything after the extension sits in `staging`: start it, check what
    /// it declares (against what the index announced, when `expected`), claim
    /// its id, move it in place and register it.
    pub(super) async fn install_staged(
        self: &Arc<Self>,
        origin: Origin,
        executable: &str,
        staging: &Path,
        expected: Option<&Declared>,
    ) -> Result<ExtensionView, Refusal> {
        let paths = self.paths()?;
        let label = executable.to_string();
        let mut launched = self
            .launch(&label, &staging.join(executable), staging)
            .await?;
        let handshake = launched.handshake.clone();
        let id = handshake.manifest.id.clone();
        let version = handshake.manifest.version.clone();
        let refusal = self
            .check(&handshake)
            .and_then(|()| {
                expected.map_or(Ok(()), |declared| declared.check(&handshake, self.product))
            })
            .and_then(|()| self.reserve(&handshake, origin.clone()));
        if let Err(refusal) = refusal {
            self.discard(&mut launched).await;
            return Err(refusal);
        }
        // From here the entry holds the id: nobody else takes it.
        let dir = paths.store.version_dir(&id, &version);
        let record = Record {
            id: id.clone(),
            name: handshake.manifest.name.clone(),
            version: version.clone(),
            dir: dir.clone(),
            executable: executable.to_string(),
            origin,
            handshake: Some(handshake.clone()),
        };
        let accepted = self.accept(&mut launched, &record, staging).await;
        match accepted {
            Ok(()) => {
                self.finish(&id, launched, Some(record));
                Ok(self.view(&id).expect("the entry was just added"))
            }
            Err(refusal) => {
                self.drop_entry(&id);
                self.discard(&mut launched).await;
                Err(refusal)
            }
        }
    }

    /// Everything between « the declarations are valid » and « it runs »:
    /// start it with its data folder, move it to its folder, remember it,
    /// register it.
    async fn accept(
        &self,
        launched: &mut Launched,
        record: &Record,
        staging: &Path,
    ) -> Result<(), Refusal> {
        let paths = self.paths()?;
        let id = &record.id;
        let data_dir = paths.data_root.join(id);
        std::fs::create_dir_all(&data_dir)
            .map_err(|e| Refusal::Disk(format!("cannot create the data folder of `{id}`: {e}")))?;
        start(&launched.target, &mut launched.process, &data_dir).await?;
        if let Some(parent) = record.dir.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Refusal::Disk(e.to_string()))?;
        }
        let _ = std::fs::remove_dir_all(&record.dir);
        std::fs::rename(staging, &record.dir).map_err(|e| {
            Refusal::Disk(format!(
                "cannot move the extension to {}: {e}",
                record.dir.display()
            ))
        })?;
        let mut records = paths.store.load();
        records.retain(|r| r.id != record.id);
        records.push(record.clone());
        paths
            .store
            .save(&records)
            .map_err(|e| Refusal::Disk(format!("cannot remember the installed extension: {e}")))?;
        self.expose(&record.id, launched)
    }

    /// Point the hooks of `id` at the process `launched` and, the first time,
    /// register the extension: from here the core's contexts ask it.
    pub(super) fn expose(&self, id: &str, launched: &Launched) -> Result<(), Refusal> {
        let hooks = self
            .entries()
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.hooks.clone())
            .ok_or(Refusal::Unavailable)?;
        hooks.up(
            launched.target.clone(),
            launched.handshake.hooks.clone().map(HookSet::of),
        );
        if hooks.is_registered() {
            return Ok(());
        }
        let registered = if self.extensions.contains(id) {
            Err(Refusal::IdTaken {
                id: id.to_string(),
                compiled: true,
            })
        } else {
            self.extensions
                .add(Box::new(RemoteExtension::new(
                    &launched.handshake,
                    hooks.clone(),
                )))
                .map_err(|e| Refusal::Invalid(e.to_string()))
        };
        match registered {
            Ok(()) => {
                hooks.set_registered(true);
                Ok(())
            }
            Err(refusal) => {
                hooks.down();
                Err(refusal)
            }
        }
    }

    /// Start `record`'s executable, check it is still that extension, tell it
    /// to start on its data and expose it. `Ok(None)`: a gesture took the
    /// extension over meanwhile (`generation` no longer matches) and the
    /// process was discarded.
    pub(super) async fn bring_up(
        &self,
        record: &Record,
        generation: Option<u64>,
    ) -> Result<Option<Launched>, Refusal> {
        let paths = self.paths()?;
        let mut launched = self
            .launch(&record.id, &record.executable_path(), &record.dir)
            .await?;
        if !self.still(&record.id, generation) {
            self.discard(&mut launched).await;
            return Ok(None);
        }
        let outcome = async {
            self.check_same(record, &launched.handshake)?;
            let data_dir = paths.data_root.join(&record.id);
            std::fs::create_dir_all(&data_dir).map_err(|e| Refusal::Disk(e.to_string()))?;
            start(&launched.target, &mut launched.process, &data_dir).await?;
            self.expose(&record.id, &launched)
        }
        .await;
        match outcome {
            Ok(()) => Ok(Some(launched)),
            Err(refusal) => {
                self.discard(&mut launched).await;
                Err(refusal)
            }
        }
    }

    /// Whether `id` is still an entry, and, when `generation` is given, still
    /// the one that generation watched.
    fn still(&self, id: &str, generation: Option<u64>) -> bool {
        self.entries()
            .iter()
            .any(|e| e.id == id && generation.is_none_or(|g| e.generation == g))
    }

    /// Start again an extension the previous run installed. A failure leaves
    /// its entry `failed`, with the reason: nothing is forgotten, the next
    /// boot tries again.
    pub(super) async fn revive(self: &Arc<Self>, record: Record) {
        let id = record.id.clone();
        match self.bring_up(&record, None).await {
            Ok(Some(launched)) => self.finish(&id, launched, None),
            Ok(None) => {}
            Err(refusal) => {
                tracing::error!("installed extension `{id}` did not start: {refusal}");
                // Counted as a crash: it is tried again, with a growing delay.
                let generation = self
                    .entries()
                    .iter()
                    .find(|e| e.id == id)
                    .map(|e| e.generation);
                if let Some(generation) = generation {
                    tokio::spawn(
                        self.clone()
                            .supervise(id, None, refusal.to_string(), generation),
                    );
                }
            }
        }
    }

    /// The executable of a known extension must still be that extension.
    fn check_same(&self, record: &Record, handshake: &Handshake) -> Result<(), Refusal> {
        self.check(handshake)?;
        if handshake.manifest.id != record.id {
            return Err(Refusal::Invalid(format!(
                "the executable now declares the id `{}`, not `{}`",
                handshake.manifest.id, record.id
            )));
        }
        Ok(())
    }

    /// Restart extension `id`: stop its process and start the same executable
    /// again, on the same data. Its entry stays registered meanwhile; its
    /// routes answer « unavailable » until it is back.
    pub async fn restart(self: &Arc<Self>, id: &str) -> Result<ExtensionView, Refusal> {
        let (record, stop, generation) = {
            let mut entries = self.entries();
            let Some(entry) = entries.iter_mut().find(|e| e.id == id) else {
                return Err(self.unknown(id));
            };
            let Some(record) = entry.record.clone() else {
                return Err(Refusal::Unavailable);
            };
            entry.state = ExtensionState::Starting;
            entry.detail = None;
            entry.target = None;
            entry.pid = None;
            entry.crashes = None;
            entry.next_try_at = None;
            // The task that watched the old process gives way to this one.
            entry.generation += 1;
            entry.hooks.down();
            (record, entry.stop.take(), entry.generation)
        };
        self.extensions.announce_changed();
        stop_process(stop).await;
        match self.bring_up(&record, Some(generation)).await {
            Ok(Some(launched)) => {
                self.finish(id, launched, None);
                Ok(self.view(id).expect("the entry is still there"))
            }
            // Removed or restarted again meanwhile: that gesture answers.
            Ok(None) => self.view(id).ok_or_else(|| self.unknown(id)),
            Err(refusal) => self.failed(id, refusal),
        }
    }

    /// Remove extension `id`: it leaves the registry (its routes answer that
    /// no such extension exists, its screen goes), its process stops, its
    /// executable is deleted. Its data folder stays.
    pub async fn remove(self: &Arc<Self>, id: &str) -> Result<(), Refusal> {
        let (stop, secret) = {
            let mut entries = self.entries();
            let Some(position) = entries.iter().position(|e| e.id == id) else {
                return Err(self.unknown(id));
            };
            let entry = entries.remove(position);
            entry.hooks.down();
            entry.hooks.set_registered(false);
            (entry.stop, entry.target.map(|target| target.secret))
        };
        self.extensions.remove(id);
        self.withdraw_skills(id).await;
        stop_process(stop).await;
        if let Some(secret) = secret {
            self.host.forget(&secret);
        }
        if let Ok(paths) = self.paths() {
            let mut records = paths.store.load();
            records.retain(|r| r.id != id);
            paths
                .store
                .save(&records)
                .map_err(|e| Refusal::Disk(format!("cannot forget the extension: {e}")))?;
            let _ = std::fs::remove_dir_all(paths.store.extension_dir(id));
        }
        self.extensions.announce_changed();
        Ok(())
    }
}
