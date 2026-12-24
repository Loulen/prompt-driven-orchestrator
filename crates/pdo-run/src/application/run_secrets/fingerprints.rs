//! The fingerprints of the Secrets confiés of a Run, in its durable store:
//! what its archive masks them with once they are erased. Every value it was
//! ever given has its own, one replaced included: the transcripts show it too.

use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use pdo_harness::domain::secret_fingerprint::SecretFingerprint;

/// Their file in the durable store of a Run (`rw-------`).
pub(crate) const FINGERPRINTS: &str = "secret-fingerprints.json";

/// Add the fingerprints of `value`. One writer at a time in a Run.
pub(crate) fn remember(durable: &Path, value: &str) -> io::Result<()> {
    let mut known = remembered(durable)?.unwrap_or_default();
    let salt = uuid::Uuid::new_v4().simple().to_string();
    known.extend(SecretFingerprint::all_of(value, &salt));
    std::fs::create_dir_all(durable)?;
    let part = durable.join(format!("{FINGERPRINTS}.part"));
    match std::fs::remove_file(&part) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&part)?;
    file.write_all(&serde_json::to_vec(&known)?)?;
    file.sync_all()?;
    std::fs::rename(&part, durable.join(FINGERPRINTS))
}

/// The fingerprints kept in `durable`; `None` when it has none.
pub(crate) fn remembered(durable: &Path) -> io::Result<Option<Vec<SecretFingerprint>>> {
    match std::fs::read(durable.join(FINGERPRINTS)) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The transcripts are masked, nothing raw is left: they serve no more.
pub(crate) fn forget(durable: &Path) {
    let _ = std::fs::remove_file(durable.join(FINGERPRINTS));
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::MetadataExt;

    use pdo_harness::domain::secret_fingerprint::KnownSecrets;
    use pdo_harness::domain::secret_mask::{mask_text, MARKER};

    use super::*;

    #[test]
    fn every_value_given_is_found_again_and_none_is_written() {
        let home = tempfile::tempdir().unwrap();
        let durable = home.path().join("runs/r1");
        assert!(remembered(&durable).unwrap().is_none());

        remember(&durable, "blue-horse").unwrap();
        remember(&durable, "green-zebra").unwrap();

        let file = durable.join(FINGERPRINTS);
        let written = std::fs::read_to_string(&file).unwrap();
        assert!(!written.contains("horse") && !written.contains("zebra"));
        assert_eq!(file.metadata().unwrap().mode() & 0o777, 0o600);
        let secrets = KnownSecrets {
            fingerprints: remembered(&durable).unwrap().unwrap(),
            ..Default::default()
        };
        assert_eq!(
            mask_text("a blue-horse, a green-zebra", &secrets),
            format!("a {MARKER}, a {MARKER}")
        );
        forget(&durable);
        assert!(remembered(&durable).unwrap().is_none());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_said_never_taken_for_none() {
        let durable = tempfile::tempdir().unwrap();
        std::fs::write(durable.path().join(FINGERPRINTS), "[{").unwrap();
        assert!(remembered(durable.path()).is_err());
        assert!(remember(durable.path(), "blue-horse").is_err());
    }
}
