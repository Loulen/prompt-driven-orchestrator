//! The gestures of the supervisor: install from a file, start again at boot,
//! restart, remove.

use std::path::Path;
use std::sync::Arc;

use pdo_extension_api::channel::Handshake;

use super::proxy::RemoteExtension;
use super::refusal::Refusal;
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
        let outcome = self
            .install_staged(path, &source_dir, &executable, &staging)
            .await;
        if outcome.is_err() {
            let _ = std::fs::remove_dir_all(&staging);
        }
        outcome
    }

    async fn install_staged(
        self: &Arc<Self>,
        path: &Path,
        source_dir: &Path,
        executable: &str,
        staging: &Path,
    ) -> Result<ExtensionView, Refusal> {
        let paths = self.paths()?;
        copy_dir(source_dir, staging)
            .map_err(|e| Refusal::Disk(format!("cannot copy the extension: {e}")))?;
        let label = executable.to_string();
        let mut launched = self
            .launch(&label, &staging.join(executable), staging)
            .await?;
        let handshake = launched.handshake.clone();
        let id = handshake.manifest.id.clone();
        let version = handshake.manifest.version.clone();
        let refusal = self
            .check(&handshake)
            .and_then(|()| self.reserve(&handshake, path));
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
            origin: Origin::File {
                path: path.display().to_string(),
            },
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
        self: &Arc<Self>,
        launched: &mut Launched,
        record: &Record,
        staging: &Path,
    ) -> Result<(), Refusal> {
        let paths = self.paths()?;
        let id = &record.id;
        let data_dir = paths.data_root.join(id);
        std::fs::create_dir_all(&data_dir)
            .map_err(|e| Refusal::Disk(format!("cannot create the data folder of `{id}`: {e}")))?;
        start(&launched.target, &data_dir).await?;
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
        self.extensions
            .add(Box::new(RemoteExtension::new(&launched.handshake, self)))
            .map_err(|e| Refusal::Invalid(e.to_string()))?;
        Ok(())
    }

    /// Start again an extension the previous run installed. A failure leaves
    /// its entry `failed`, with the reason: nothing is forgotten, the next
    /// boot tries again.
    pub(super) async fn revive(self: &Arc<Self>, record: Record) {
        let id = record.id.clone();
        match self.revive_checked(&record).await {
            Ok(launched) => self.finish(&id, launched, None),
            Err(refusal) => {
                tracing::error!("installed extension `{id}` did not start: {refusal}");
                self.fail(&id, refusal.to_string());
            }
        }
    }

    async fn revive_checked(self: &Arc<Self>, record: &Record) -> Result<Launched, Refusal> {
        let paths = self.paths()?;
        let mut launched = self
            .launch(&record.id, &record.executable_path(), &record.dir)
            .await?;
        let outcome = async {
            self.check_same(record, &launched.handshake)?;
            if self.extensions.contains(&record.id) {
                return Err(Refusal::IdTaken {
                    id: record.id.clone(),
                    compiled: true,
                });
            }
            let data_dir = paths.data_root.join(&record.id);
            std::fs::create_dir_all(&data_dir).map_err(|e| Refusal::Disk(e.to_string()))?;
            start(&launched.target, &data_dir).await?;
            self.extensions
                .add(Box::new(RemoteExtension::new(&launched.handshake, self)))
                .map_err(|e| Refusal::Invalid(e.to_string()))
        }
        .await;
        match outcome {
            Ok(()) => Ok(launched),
            Err(refusal) => {
                self.discard(&mut launched).await;
                Err(refusal)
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
        let (record, stop) = {
            let mut entries = self.entries();
            let Some(entry) = entries.iter_mut().find(|e| e.id == id) else {
                return Err(self.unknown(id));
            };
            let Some(record) = entry.record.clone() else {
                return Err(Refusal::Unavailable);
            };
            entry.state = ExtensionState::Starting;
            entry.detail = None;
            entry.link = None;
            entry.pid = None;
            (record, entry.stop.take())
        };
        self.extensions.announce_changed();
        stop_process(stop).await;
        let paths = self.paths()?;
        let launched = match self
            .launch(&record.id, &record.executable_path(), &record.dir)
            .await
        {
            Ok(launched) => launched,
            Err(refusal) => return self.failed(id, refusal),
        };
        let mut launched = launched;
        let again = async {
            self.check_same(&record, &launched.handshake)?;
            let data_dir = paths.data_root.join(&record.id);
            std::fs::create_dir_all(&data_dir).map_err(|e| Refusal::Disk(e.to_string()))?;
            start(&launched.target, &data_dir).await
        }
        .await;
        match again {
            Ok(()) => {
                self.finish(id, launched, None);
                Ok(self.view(id).expect("the entry is still there"))
            }
            Err(refusal) => {
                self.discard(&mut launched).await;
                self.failed(id, refusal)
            }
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
            (entry.stop, entry.link.map(|link| link.secret))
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
