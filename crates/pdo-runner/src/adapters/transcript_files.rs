//! The daemon's mirror of a Run's transcripts, written from what a Runner
//! sends (CORE-439): a relayed transcript grows in place, a replaced one is a
//! new file, and the Fin de nœud's whole transcript replaces the relayed
//! copy. Confined as [`write_confined`](super::files::write_confined): a Runner is not trusted with
//! the daemon's disk.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context};

use super::files::confined;
use crate::domain::contract::FileBlob;

/// How large a whole transcript a Fin de nœud carries (gzip-compressed) may
/// grow once decompressed: a Runner does not fill the daemon's memory.
const MAX_UNZIPPED_TRANSCRIPT_BYTES: u64 = 64 * 1024 * 1024;

/// The length of `rel` under `root`, 0 when it does not exist.
pub fn confined_len(root: &Path, rel: &str) -> anyhow::Result<u64> {
    let path = confined(root, rel)?;
    Ok(std::fs::metadata(path).map(|m| m.len()).unwrap_or(0))
}

/// Add `bytes` at the end of `rel` under `root` (made when missing), or
/// replace its content with them; its length after. Confined as
/// [`write_confined`](super::files::write_confined). A replaced file is a new file (written aside, then
/// renamed over): a reader that follows the file by what it gained sees
/// another file, never an append.
pub fn append_confined(root: &Path, rel: &str, bytes: &[u8], replace: bool) -> anyhow::Result<u64> {
    let path = confined(root, rel)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    if replace {
        let mut aside = path.clone().into_os_string();
        aside.push(".replacing");
        let aside = PathBuf::from(aside);
        std::fs::write(&aside, bytes).with_context(|| format!("write {}", aside.display()))?;
        std::fs::rename(&aside, &path).with_context(|| format!("replace {}", path.display()))?;
        return Ok(bytes.len() as u64);
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("open {}", path.display()))?;
    file.write_all(bytes)
        .with_context(|| format!("write {}", path.display()))?;
    Ok(file.metadata()?.len())
}

/// Write the transcripts a Fin de nœud carried under `root`, each one
/// replacing the copy the relay wrote unless it is the same: confined as
/// [`write_confined`](super::files::write_confined), a link left out.
pub fn replace_transcripts(root: &Path, blobs: &[FileBlob]) -> anyhow::Result<()> {
    for blob in blobs {
        if blob.link.is_some() || blob.dir {
            continue;
        }
        let bytes = if blob.gzip {
            gunzip_at_most(&blob.bytes, MAX_UNZIPPED_TRANSCRIPT_BYTES)
                .with_context(|| format!("decompress {}", blob.path))?
        } else {
            blob.bytes.clone()
        };
        let path = confined(root, &blob.path)?;
        if std::fs::read(&path).is_ok_and(|had| had == bytes) {
            continue;
        }
        append_confined(root, &blob.path, &bytes, true)?;
    }
    Ok(())
}

/// `gzip` decompressed, refused past `max` bytes: a Runner does not fill
/// the daemon's memory.
pub fn gunzip_at_most(gzip: &[u8], max: u64) -> anyhow::Result<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(gzip)
        .take(max + 1)
        .read_to_end(&mut out)
        .context("decompress")?;
    if out.len() as u64 > max {
        bail!("more than {max} bytes once decompressed");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::files::{gzip, gzip_blob};

    #[cfg(unix)]
    fn inode(path: &Path) -> u64 {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path).unwrap().ino()
    }

    #[test]
    fn a_relayed_transcript_grows_in_place_and_a_replaced_one_is_a_new_file() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(confined_len(root.path(), "p/s.jsonl").unwrap(), 0);
        assert_eq!(
            append_confined(root.path(), "p/s.jsonl", b"a\n", false).unwrap(),
            2
        );
        let path = root.path().join("p/s.jsonl");
        let first = inode(&path);
        assert_eq!(
            append_confined(root.path(), "p/s.jsonl", b"b\n", false).unwrap(),
            4
        );
        assert_eq!(inode(&path), first, "an append keeps the file");
        assert_eq!(
            append_confined(root.path(), "p/s.jsonl", b"rewritten\n", true).unwrap(),
            10
        );
        assert_ne!(inode(&path), first, "a replace is another file");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "rewritten\n");
        assert!(append_confined(root.path(), "../s.jsonl", b"x", false).is_err());
    }

    #[test]
    fn the_transcripts_of_a_fin_de_noeud_replace_the_relayed_copy_only_when_they_differ() {
        let root = tempfile::tempdir().unwrap();
        append_confined(root.path(), "s.jsonl", b"a\n", false).unwrap();
        let path = root.path().join("s.jsonl");
        let relayed = inode(&path);
        let same = gzip_blob(&path, "s.jsonl").unwrap();
        replace_transcripts(root.path(), &[same]).unwrap();
        assert_eq!(inode(&path), relayed, "the same content is left as is");
        let whole = FileBlob {
            path: "s.jsonl".into(),
            bytes: gzip(b"a\nb\n"),
            gzip: true,
            link: None,
            overwrite: true,
            dir: false,
        };
        replace_transcripts(root.path(), &[whole]).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a\nb\n");
    }

    #[test]
    fn a_decompressed_delta_is_bounded() {
        let big = gzip(&vec![b'x'; 2048]);
        assert_eq!(gunzip_at_most(&big, 2048).unwrap().len(), 2048);
        assert!(gunzip_at_most(&big, 2047).is_err());
    }
}
