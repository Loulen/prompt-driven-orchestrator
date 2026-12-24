//! What the daemon remembers of the installed extensions, so it starts them
//! again: `installed.json`, the Sandbox they impose (`sandbox-floors.json`) and
//! each executable's folder, under `~/.pdo/extension-bin/`. Executables live apart from the data folders
//! (`~/.pdo/extensions/<id>/`): removing an extension never touches its data.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pdo_extension_api::SandboxFloor;
use serde::{Deserialize, Serialize};

/// Where an installed extension came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Origin {
    /// A folder (or an executable) on the daemon's machine.
    File { path: String },
    /// A version a Source d'extensions publishes: `repo` is the Source
    /// (`owner/name`, or the address of its index), `tag` the version the
    /// executable was downloaded as (an install before the index: the tag of
    /// its Release). The field keeps its name so earlier records still read.
    Release { repo: String, tag: String },
    /// It came from a Source, and that Source was removed since.
    Detached { repo: String, tag: String },
}

/// One installed extension, as it is persisted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub name: String,
    pub version: String,
    /// The folder holding the executable: `<root>/<id>/<version>`.
    pub dir: PathBuf,
    /// The executable's file name in [`Record::dir`].
    pub executable: String,
    pub origin: Origin,
    /// What the extension declared when it was installed: with it the daemon
    /// registers the extension before its process answers, so its `authorize`
    /// refuses meanwhile. Absent from a list written before hooks crossed the
    /// channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handshake: Option<pdo_extension_api::channel::Handshake>,
}

impl Record {
    pub fn executable_path(&self) -> PathBuf {
        self.dir.join(&self.executable)
    }
}

/// The file of the floors ([`Store::load_floors`]).
const FLOORS: &str = "sandbox-floors.json";

/// The folder of the executables and the list of what is installed.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn list_path(&self) -> PathBuf {
        self.root.join("installed.json")
    }

    /// The folder an extension of this id and version lives in once accepted.
    pub fn version_dir(&self, id: &str, version: &str) -> PathBuf {
        self.root.join(id).join(version)
    }

    /// The folder every version of `id` lives in.
    pub fn extension_dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    /// A fresh folder to copy an executable into before it is known what it
    /// is (its id and version come from its handshake). On the same
    /// filesystem as the final folder, so accepting it is a rename.
    pub fn staging_dir(&self) -> std::io::Result<PathBuf> {
        let dir = self.root.join(format!(".staging-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// The installed extensions, in installation order. An unreadable list is
    /// an empty one, said in the log: the daemon starts anyway.
    pub fn load(&self) -> Vec<Record> {
        let path = self.list_path();
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Vec::new();
        };
        serde_json::from_str(&text).unwrap_or_else(|e| {
            tracing::error!(
                "the list of installed extensions {} is unreadable ({e}): none is started",
                path.display()
            );
            Vec::new()
        })
    }

    /// Replace the list, atomically.
    pub fn save(&self, records: &[Record]) -> std::io::Result<()> {
        self.replace("installed.json", &records)
    }

    /// The Plancher imposé each extension posed, by id. An unreadable file is
    /// an empty one, said in the log.
    pub fn load_floors(&self) -> BTreeMap<String, SandboxFloor> {
        let path = self.root.join(FLOORS);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return BTreeMap::new(),
            Err(e) => {
                tracing::error!("cannot read {}: {e}", path.display());
                return BTreeMap::new();
            }
        };
        serde_json::from_str(&text).unwrap_or_else(|e| {
            tracing::error!(
                "{} is unreadable ({e}): no Sandbox is imposed until the extensions start",
                path.display()
            );
            BTreeMap::new()
        })
    }

    /// Replace the floors, atomically.
    pub fn save_floors(&self, floors: &BTreeMap<String, SandboxFloor>) -> std::io::Result<()> {
        self.replace(FLOORS, floors)
    }

    /// Replace the file `name` with `content`, atomically.
    fn replace(&self, name: &str, content: &impl Serialize) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        let tmp = self.root.join(format!(".{name}.tmp"));
        std::fs::write(&tmp, serde_json::to_vec_pretty(content)?)?;
        std::fs::rename(&tmp, self.root.join(name))
    }
}

/// Copy folder `from` into `to` (created), files and sub-folders, keeping the
/// permissions of the executable.
pub fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str) -> Record {
        Record {
            id: id.into(),
            name: id.into(),
            version: "1.0.0".into(),
            dir: PathBuf::from("/bin").join(id),
            executable: "extension".into(),
            origin: Origin::File {
                path: "/somewhere".into(),
            },
            handshake: None,
        }
    }

    #[test]
    fn the_list_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("bin"));
        assert!(store.load().is_empty());
        store.save(&[record("a"), record("b")]).unwrap();
        assert_eq!(
            Store::new(dir.path().join("bin")).load(),
            [record("a"), record("b")]
        );
    }

    #[test]
    fn an_unreadable_list_starts_nothing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("installed.json"), "not json").unwrap();
        assert!(Store::new(dir.path()).load().is_empty());
    }

    #[test]
    fn a_folder_is_copied_whole() {
        let from = tempfile::tempdir().unwrap();
        std::fs::create_dir(from.path().join("ui")).unwrap();
        std::fs::write(from.path().join("extension"), "x").unwrap();
        std::fs::write(from.path().join("ui/bundle.js"), "y").unwrap();
        let to = tempfile::tempdir().unwrap();
        copy_dir(from.path(), &to.path().join("copy")).unwrap();
        assert_eq!(
            std::fs::read_to_string(to.path().join("copy/ui/bundle.js")).unwrap(),
            "y"
        );
    }
}
