//! What a [`FileBlob`] carries, read against the file it would replace.

use std::io::Read;
use std::path::Path;

use anyhow::Context;

use super::safe_relative;
use crate::domain::contract::FileBlob;

/// The bytes `blob` carries.
pub(super) fn content(blob: &FileBlob) -> anyhow::Result<Vec<u8>> {
    if !blob.gzip {
        return Ok(blob.bytes.clone());
    }
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(blob.bytes.as_slice())
        .read_to_end(&mut out)
        .with_context(|| format!("decompress {}", blob.path))?;
    Ok(out)
}

/// Whether the file under `root` that `blob` would replace starts with what it
/// carries, and is longer.
pub(crate) fn goes_on_from(root: &Path, blob: &FileBlob) -> anyhow::Result<bool> {
    let Ok(held) = std::fs::read(root.join(safe_relative(&blob.path)?)) else {
        return Ok(false);
    };
    let received = content(blob)?;
    Ok(held.len() > received.len() && held.starts_with(&received))
}

#[cfg(test)]
mod tests {
    use super::super::gzip;
    use super::*;

    #[test]
    fn a_file_goes_on_from_what_it_starts_with_and_from_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("sid.jsonl"), "a\nb\n").unwrap();
        let from = |path: &str, received: &str| {
            let blob = FileBlob {
                path: path.into(),
                bytes: gzip(received.as_bytes()),
                gzip: true,
                link: None,
                overwrite: true,
                dir: false,
            };
            goes_on_from(dir.path(), &blob).unwrap()
        };
        assert!(from("sid.jsonl", "a\n"));
        assert!(!from("sid.jsonl", "a\nb\n"), "the same");
        assert!(!from("sid.jsonl", "a\nb\nc\n"), "older than what comes");
        assert!(!from("sid.jsonl", "c\n"), "another conversation");
        assert!(!from("absent.jsonl", ""));
    }
}
