//! Removing a folder of a teardown, saying which folder refused: the person
//! who reads the Archivage incomplet fixes that folder, then retries.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// Why a folder could not be removed: the `error`, and the `folder` whose
/// content or own removal it stopped at.
#[derive(Debug)]
pub(super) struct Refusal {
    pub error: io::Error,
    pub folder: PathBuf,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} on {}", self.error, self.folder.display())
    }
}

/// Remove `dir` and everything it holds. `std::fs::remove_dir_all` stops at
/// its first error without saying where: when it fails, a second pass
/// removes what it can and finds the folder that refuses.
pub(super) fn remove_tree(dir: &Path) -> Result<(), Refusal> {
    if std::fs::remove_dir_all(dir).is_ok() {
        return Ok(());
    }
    empty(dir)?;
    std::fs::remove_dir(dir).map_err(|error| refusal(dir, error))
}

/// Remove what `dir` holds, depth first. A file or a folder that cannot be
/// unlinked is refused by `dir`, the folder whose rights forbid it.
fn empty(dir: &Path) -> Result<(), Refusal> {
    let entries = std::fs::read_dir(dir).map_err(|error| refusal(dir, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| refusal(dir, error))?;
        let path = entry.path();
        // Never through a link: a link to a folder is removed as a file.
        let is_dir = match entry.file_type() {
            Ok(kind) => kind.is_dir(),
            Err(_) => path.symlink_metadata().is_ok_and(|meta| meta.is_dir()),
        };
        if is_dir {
            empty(&path)?;
            std::fs::remove_dir(&path)
        } else {
            std::fs::remove_file(&path)
        }
        .map_err(|error| refusal(dir, error))?;
    }
    Ok(())
}

fn refusal(folder: &Path, error: io::Error) -> Refusal {
    Refusal {
        error,
        folder: folder.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn set_mode(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    /// Whether the rights of `locked` hold: root ignores them, and the test
    /// has nothing to show then.
    fn rights_hold(locked: &Path) -> bool {
        let probe = locked.join(".probe");
        let held = std::fs::write(&probe, b"").is_err();
        let _ = std::fs::remove_file(probe);
        held
    }

    #[test]
    fn a_tree_is_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("run");
        std::fs::create_dir_all(dir.join("a/b")).unwrap();
        std::fs::write(dir.join("a/b/f"), b"x").unwrap();
        remove_tree(&dir).unwrap();
        assert!(!dir.exists());
    }

    #[test]
    fn a_read_only_folder_is_named_as_the_one_that_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("run");
        let locked = dir.join("worktree/build/cache");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(locked.join("blob.bin"), b"x").unwrap();
        std::fs::write(dir.join("other.txt"), b"x").unwrap();
        set_mode(&locked, 0o555);
        if !rights_hold(&locked) {
            set_mode(&locked, 0o755);
            return;
        }

        let refused = remove_tree(&dir).unwrap_err();
        set_mode(&locked, 0o755);
        assert_eq!(refused.folder, locked);
        assert_eq!(refused.error.kind(), io::ErrorKind::PermissionDenied);
        assert!(refused
            .to_string()
            .ends_with(&format!(" on {}", locked.display())));
    }

    #[test]
    fn an_unreadable_folder_is_named_as_the_one_that_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("run");
        let locked = dir.join("secret");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(locked.join("f"), b"x").unwrap();
        set_mode(&locked, 0o000);
        if !rights_hold(&locked) {
            set_mode(&locked, 0o755);
            return;
        }

        let refused = remove_tree(&dir).unwrap_err();
        set_mode(&locked, 0o755);
        assert_eq!(refused.folder, locked);
    }
}
