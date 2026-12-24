//! The Dossiers privés of the Runs (CONTEXT.md, *Dossier privé du Run*) a
//! Runner makes itself, as the user its sessions run as: one folder by Run
//! under a base of its own, both closed to every other user; and the Secrets
//! confiés in them ([`secrets`]).

mod secrets;

use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use pdo_extension_api::RunnerPrivateDirs;

use crate::domain::contract::SecretValue;
use crate::domain::placement::plain_id;

/// `rwx------`: its owner's alone.
const PRIVATE: u32 = 0o700;

/// The Dossiers privés under `base`: `<base>/<run id>`.
pub struct OwnPrivateDirs {
    base: PathBuf,
}

impl OwnPrivateDirs {
    pub fn under(base: impl Into<PathBuf>) -> Self {
        Self { base: base.into() }
    }

    /// Where the folder of `run_id` is, made or not.
    fn path(&self, run_id: &str) -> Result<PathBuf, String> {
        if plain_id(run_id) {
            Ok(self.base.join(run_id))
        } else {
            Err(format!("`{run_id}` names no Run"))
        }
    }

    /// The folder of `run_id`, when something is on the disk there.
    pub fn left(&self, run_id: &str) -> Option<PathBuf> {
        let path = self.path(run_id).ok()?;
        path.symlink_metadata().is_ok().then_some(path)
    }

    /// The secrets of `run_id`, with their values.
    pub fn secrets(&self, run_id: &str) -> Result<Vec<(String, SecretValue)>, String> {
        secrets::read_all(&self.path(run_id)?)
    }
}

impl RunnerPrivateDirs for OwnPrivateDirs {
    fn create(&self, run_id: &str) -> Result<PathBuf, String> {
        let path = self.path(run_id)?;
        let refused = |at: &Path, e: io::Error| {
            format!("the private folder {} cannot be made: {e}", at.display())
        };
        if let Some(parent) = self.base.parent() {
            std::fs::create_dir_all(parent).map_err(|e| refused(parent, e))?;
        }
        for dir in [&self.base, &path] {
            closed_dir(dir).map_err(|e| refused(dir, e))?;
        }
        Ok(path)
    }

    fn remove(&self, run_id: &str) -> Result<(), String> {
        let path = self.path(run_id)?;
        remove(&path).map_err(|e| {
            format!(
                "Removing the Run's private folder {} failed: {e}",
                path.display()
            )
        })
    }

    fn put_secret(&self, run_id: &str, name: &str, value: &[u8]) -> Result<(), String> {
        secrets::put(&self.create(run_id)?, name, value)
    }

    fn secret_names(&self, run_id: &str) -> Result<Vec<String>, String> {
        secrets::names(&self.path(run_id)?)
    }

    fn remove_secrets(&self, run_id: &str) -> Result<(), String> {
        secrets::remove_all(&self.path(run_id)?)
    }
}

/// Make `dir`, its owner's alone from its creation; one already there is kept
/// and closed again. Whatever else bears its name (a link, a file, another
/// user's folder) is refused: it is not this Runner's to write in.
fn closed_dir(dir: &Path) -> io::Result<()> {
    match std::fs::DirBuilder::new().mode(PRIVATE).create(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let found = dir.symlink_metadata()?;
    if !found.is_dir() {
        return Err(io::Error::other("what is there is not a folder"));
    }
    if found.uid() != pdo_sandbox::adapters::host::host_uid() {
        return Err(io::Error::other("the folder there is another user's"));
    }
    // The umask may have taken rights from the creation, a session changed them.
    if found.mode() & 0o7777 != PRIVATE {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(PRIVATE))?;
    }
    Ok(())
}

/// Remove `path` and all it holds; nothing there is done already. A link is
/// removed, never followed.
fn remove(path: &Path) -> io::Result<()> {
    let found = match path.symlink_metadata() {
        Ok(found) => found,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if !found.is_dir() {
        return std::fs::remove_file(path);
    }
    if std::fs::remove_dir_all(path).is_ok() {
        return Ok(());
    }
    // A folder its session made read-only holds its content back.
    open_dirs(path)?;
    std::fs::remove_dir_all(path)
}

/// Give back to their owner the rights on `dir` and every folder in it.
fn open_dirs(dir: &Path) -> io::Result<()> {
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(PRIVATE))?;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            open_dirs(&entry.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(path: &Path) -> u32 {
        path.symlink_metadata().unwrap().mode() & 0o7777
    }

    fn set_mode(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn each_run_has_its_own_folder_closed_to_every_other_user() {
        let home = tempfile::tempdir().unwrap();
        let dirs = OwnPrivateDirs::under(home.path().join(".pdo/private"));
        assert_eq!(dirs.left("r1"), None);

        let one = dirs.create("r1").unwrap();
        let two = dirs.create("r2").unwrap();

        assert_eq!(one, home.path().join(".pdo/private/r1"));
        assert_ne!(one, two);
        assert_eq!((mode(&one), mode(&two)), (0o700, 0o700));
        assert_eq!(mode(one.parent().unwrap()), 0o700, "its siblings unlisted");
        assert_eq!(dirs.left("r1"), Some(one));
    }

    #[test]
    fn made_again_it_keeps_what_it_holds_and_closes_what_was_opened() {
        let home = tempfile::tempdir().unwrap();
        let dirs = OwnPrivateDirs::under(home.path().join("private"));
        let dir = dirs.create("r1").unwrap();
        std::fs::write(dir.join("kept"), "x").unwrap();
        set_mode(&dir, 0o755);

        assert_eq!(dirs.create("r1").unwrap(), dir);

        assert_eq!(mode(&dir), 0o700);
        assert_eq!(std::fs::read_to_string(dir.join("kept")).unwrap(), "x");
    }

    #[test]
    fn a_link_a_file_or_a_name_that_is_no_run_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let base = home.path().join("private");
        let dirs = OwnPrivateDirs::under(&base);
        dirs.create("other").unwrap();
        let elsewhere = home.path().join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        set_mode(&elsewhere, 0o755);
        std::os::unix::fs::symlink(&elsewhere, base.join("linked")).unwrap();
        std::fs::write(base.join("file"), "").unwrap();

        for run in ["linked", "file"] {
            let refused = dirs.create(run).unwrap_err();
            assert!(refused.contains("not a folder"), "{refused}");
        }
        assert_eq!(mode(&elsewhere), 0o755, "the link is not followed");
        for run in ["", "..", "../elsewhere", "a/b"] {
            assert!(dirs.create(run).is_err(), "{run:?}");
            assert!(dirs.remove(run).is_err(), "{run:?}");
        }
    }

    #[test]
    fn removed_nothing_of_it_is_left_and_the_others_stay() {
        let home = tempfile::tempdir().unwrap();
        let dirs = OwnPrivateDirs::under(home.path().join("private"));
        let one = dirs.create("r1").unwrap();
        let two = dirs.create("r2").unwrap();
        let outside = home.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("f"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, one.join("link")).unwrap();
        // A folder a tool left read-only (a module cache) goes too.
        std::fs::create_dir_all(one.join("a/b")).unwrap();
        std::fs::write(one.join("a/b/f"), "x").unwrap();
        set_mode(&one.join("a/b"), 0o500);

        dirs.remove("r1").unwrap();

        assert!(!one.exists());
        assert_eq!(dirs.left("r1"), None);
        assert!(two.exists());
        assert!(outside.join("f").exists(), "a link is not followed");
        dirs.remove("r1").unwrap();
    }
}
