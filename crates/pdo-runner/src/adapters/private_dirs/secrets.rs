//! The Secrets confiés in a Dossier privé (`run_dir`): one file by secret in
//! [`RUN_SECRETS_DIR`], its owner's alone. No reason says a value.

use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use pdo_extension_api::RUN_SECRETS_DIR;
use pdo_workspace::domain::declared_env::secret_name_refusal;

use super::{closed_dir, remove};
use crate::domain::contract::SecretValue;

/// `rw-------`: its owner's alone.
const PRIVATE_FILE: u32 = 0o600;

/// Write `name`, whole or not at all: a node may be reading it.
pub(super) fn put(run_dir: &Path, name: &str, value: &[u8]) -> Result<(), String> {
    let dir = run_dir.join(RUN_SECRETS_DIR);
    // Two may write the same secret at once, never the same file.
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let write = WRITES.fetch_add(1, Ordering::Relaxed);
    let part = dir.join(format!(".{name}.{}.{write}", std::process::id()));
    let written = closed_dir(&dir).and_then(|()| {
        // Left by a process of the same number that stopped while writing.
        let _ = std::fs::remove_file(&part);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(PRIVATE_FILE)
            .open(&part)?;
        file.write_all(value)?;
        std::fs::rename(&part, dir.join(name))
    });
    written.map_err(|e| {
        let _ = std::fs::remove_file(&part);
        format!(
            "the secret {name} cannot be written in {}: {e}",
            dir.display()
        )
    })
}

pub(super) fn names(run_dir: &Path) -> Result<Vec<String>, String> {
    let dir = run_dir.join(RUN_SECRETS_DIR);
    let unreadable = |e: io::Error| format!("the secrets in {} cannot be read: {e}", dir.display());
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(unreadable(e)),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(unreadable)?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let secret = secret_name_refusal(&name).is_none();
        if secret && entry.file_type().map_err(unreadable)?.is_file() {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

pub(super) fn read_all(run_dir: &Path) -> Result<Vec<(String, SecretValue)>, String> {
    let dir = run_dir.join(RUN_SECRETS_DIR);
    names(run_dir)?
        .into_iter()
        .map(|name| match std::fs::read(dir.join(&name)) {
            Ok(value) => Ok((name, SecretValue::new(value))),
            Err(e) => Err(format!("the secret {name} cannot be read: {e}")),
        })
        .collect()
}

pub(super) fn remove_all(run_dir: &Path) -> Result<(), String> {
    let dir = run_dir.join(RUN_SECRETS_DIR);
    remove(&dir).map_err(|e| format!("Erasing the secrets in {} failed: {e}", dir.display()))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::MetadataExt;

    use pdo_extension_api::RunnerPrivateDirs;

    use super::super::OwnPrivateDirs;
    use super::*;

    fn value(secrets: &[(String, SecretValue)], name: &str) -> Vec<u8> {
        let found = secrets.iter().find(|(n, _)| n == name);
        found.expect(name).1.expose().to_vec()
    }

    #[test]
    fn a_secret_is_a_file_of_its_run_closed_to_every_other_user() {
        let home = tempfile::tempdir().unwrap();
        let dirs = OwnPrivateDirs::under(home.path().join("private"));
        assert_eq!(dirs.secret_names("r1").unwrap(), Vec::<String>::new());

        dirs.put_secret("r1", "DEMO", b"one").unwrap();
        dirs.put_secret("r1", "DEMO", b"two").unwrap();
        dirs.put_secret("r1", "A_KEY", b"line\nline\n").unwrap();

        assert_eq!(dirs.secret_names("r1").unwrap(), ["A_KEY", "DEMO"]);
        assert_eq!(dirs.secret_names("r2").unwrap(), Vec::<String>::new());
        let kept = dirs.secrets("r1").unwrap();
        assert_eq!(value(&kept, "DEMO"), b"two");
        assert_eq!(value(&kept, "A_KEY"), b"line\nline\n");
        let dir = home.path().join("private/r1").join(RUN_SECRETS_DIR);
        let mode = |path: &Path| path.symlink_metadata().unwrap().mode() & 0o7777;
        assert_eq!((mode(&dir), mode(&dir.join("DEMO"))), (0o700, 0o600));
        let files = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(files, 2, "nothing left of the writing");
    }

    #[test]
    fn erased_the_secrets_go_and_the_rest_of_the_folder_stays() {
        let home = tempfile::tempdir().unwrap();
        let dirs = OwnPrivateDirs::under(home.path().join("private"));
        dirs.put_secret("r1", "DEMO", b"one").unwrap();
        dirs.put_secret("r2", "DEMO", b"one").unwrap();
        let folder = dirs.create("r1").unwrap();
        std::fs::write(folder.join("theirs"), "x").unwrap();

        dirs.remove_secrets("r1").unwrap();
        dirs.remove_secrets("r1").unwrap();

        assert!(!folder.join(RUN_SECRETS_DIR).exists());
        assert!(folder.join("theirs").is_file());
        assert_eq!(dirs.secret_names("r2").unwrap(), ["DEMO"]);
        dirs.remove_secrets("never-made").unwrap();
    }

    #[test]
    fn a_link_in_place_of_the_folder_is_refused_without_a_word_of_the_value() {
        let home = tempfile::tempdir().unwrap();
        let dirs = OwnPrivateDirs::under(home.path().join("private"));
        let elsewhere = home.path().join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        let link = dirs.create("r1").unwrap().join(RUN_SECRETS_DIR);
        std::os::unix::fs::symlink(&elsewhere, link).unwrap();

        let refused = dirs.put_secret("r1", "DEMO", b"blue-horse").unwrap_err();

        assert!(
            refused.contains("DEMO") && !refused.contains("blue"),
            "{refused}"
        );
        assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    }
}
