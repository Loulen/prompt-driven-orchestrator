//! How the files of one seed are split into several `Seed` requests, so that
//! no frame of the link exceeds what a transport carries (CORE-504, ADR-0114
//! §29). Pure: the daemon collects the files, this decides the batches, the
//! daemon sends them one after the other.

use crate::domain::contract::FileBlob;

/// A file larger than this is not shipped across the link (logged): the link
/// carries a Run's texts and captures, not its build products. In base64, it
/// still fits in one frame ([`MAX_FRAME_BYTES`](super::contract::wire::MAX_FRAME_BYTES)),
/// like a live file ([`MAX_RELAYED_FILE_BYTES`](super::folder_relay::MAX_RELAYED_FILE_BYTES)).
pub const MAX_SHIPPED_BYTES: u64 = 8 * 1024 * 1024;

/// How many encoded bytes one `Seed` carries at most: the rest goes in the
/// next one. A single file larger than the budget still goes, alone.
pub const SEED_BATCH_BUDGET_BYTES: u64 = 4 * 1024 * 1024;

/// What a blob weighs once serialized: its content in base64, its path and
/// link target, and the JSON around them.
pub fn encoded_len(blob: &FileBlob) -> u64 {
    const JSON_OVERHEAD: u64 = 96;
    let content = (blob.bytes.len() as u64).div_ceil(3) * 4;
    let link = blob.link.as_ref().map_or(0, |l| l.len() as u64);
    content + blob.path.len() as u64 + link + JSON_OVERHEAD
}

/// What the name of a file the sender kept ends with, in its place: the
/// note that says so ([`not_shipped_note`]).
pub const NOT_SHIPPED_SUFFIX: &str = ".not-shipped.md";

/// The note that stands, next to where it would be, for the file at `path`
/// (`len` bytes) that stayed on the sending end because it is over
/// [`MAX_SHIPPED_BYTES`]: the receiver sees that it exists, where, and why
/// it is missing, instead of nothing.
pub fn not_shipped_note(path: &str, len: u64) -> FileBlob {
    let name = path.rsplit('/').next().unwrap_or(path);
    let text = format!(
        "# `{name}` stayed on the Runner\n\n\
         This file ({len} bytes) is over the {MAX_SHIPPED_BYTES}-byte limit (8 MiB) of what \
         crosses the runner link (ADR-0114 §29): it was not shipped. It is still on the \
         Runner's disk, at `{path}` in the Run's workspace.\n"
    );
    FileBlob {
        path: format!("{path}{NOT_SHIPPED_SUFFIX}"),
        bytes: text.into_bytes(),
        gzip: false,
        link: None,
        overwrite: true,
        dir: false,
    }
}

/// `blobs` in batches of at most `budget` encoded bytes, in order: a blob
/// larger than the budget makes a batch of its own. No batch when there is
/// nothing to send.
pub fn split(blobs: Vec<FileBlob>, budget: u64) -> Vec<Vec<FileBlob>> {
    let mut batches: Vec<Vec<FileBlob>> = Vec::new();
    let mut current: Vec<FileBlob> = Vec::new();
    let mut spent = 0u64;
    for blob in blobs {
        let len = encoded_len(&blob);
        if !current.is_empty() && spent + len > budget {
            batches.push(std::mem::take(&mut current));
            spent = 0;
        }
        spent += len;
        current.push(blob);
    }
    if !current.is_empty() {
        batches.push(current);
    }
    batches
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: usize = 1024 * 1024;

    fn file(path: &str, len: usize) -> FileBlob {
        FileBlob {
            path: path.into(),
            bytes: vec![7; len],
            gzip: false,
            link: None,
            overwrite: false,
            dir: false,
        }
    }

    fn paths(batches: &[Vec<FileBlob>]) -> Vec<String> {
        batches.iter().flatten().map(|b| b.path.clone()).collect()
    }

    #[test]
    fn twenty_mib_go_in_batches_under_the_budget_in_order_none_lost() {
        let blobs: Vec<FileBlob> = (0..20).map(|i| file(&format!("f{i:02}"), MIB)).collect();
        let expected: Vec<String> = blobs.iter().map(|b| b.path.clone()).collect();
        let batches = split(blobs, SEED_BATCH_BUDGET_BYTES);
        assert!(batches.len() >= 5, "{} batches", batches.len());
        for batch in &batches {
            let size: u64 = batch.iter().map(encoded_len).sum();
            assert!(size <= SEED_BATCH_BUDGET_BYTES, "a batch of {size} bytes");
        }
        assert_eq!(paths(&batches), expected);
    }

    #[test]
    fn a_blob_larger_than_the_budget_goes_alone() {
        let blobs = vec![file("a", 10), file("big", 5 * MIB), file("c", 10)];
        let batches = split(blobs, SEED_BATCH_BUDGET_BYTES);
        let shapes: Vec<Vec<String>> = batches
            .iter()
            .map(|b| b.iter().map(|f| f.path.clone()).collect())
            .collect();
        assert_eq!(shapes, vec![vec!["a"], vec!["big"], vec!["c"]]);
    }

    #[test]
    fn nothing_to_send_makes_no_batch_and_dirs_and_links_weigh_their_path() {
        assert!(split(Vec::new(), SEED_BATCH_BUDGET_BYTES).is_empty());
        let dir = FileBlob {
            dir: true,
            ..file("some/dir", 0)
        };
        let link = FileBlob {
            link: Some("../target".into()),
            ..file("a/link", 0)
        };
        assert!(encoded_len(&dir) < 200);
        assert!(encoded_len(&link) < 200);
        assert_eq!(split(vec![dir, link], SEED_BATCH_BUDGET_BYTES).len(), 1);
    }

    #[test]
    fn a_file_kept_on_the_runner_is_named_with_its_size_and_the_limit_in_a_note() {
        let note = not_shipped_note(".pdo/artifacts/d/iter-1/out/walkthrough.gif", 12_000_000);
        assert_eq!(
            note.path,
            format!(".pdo/artifacts/d/iter-1/out/walkthrough.gif{NOT_SHIPPED_SUFFIX}")
        );
        assert!(note.overwrite && !note.gzip && !note.dir && note.link.is_none());
        let text = String::from_utf8(note.bytes).unwrap();
        assert!(text.contains("`walkthrough.gif`"), "{text}");
        assert!(text.contains("12000000 bytes"), "{text}");
        assert!(text.contains(&MAX_SHIPPED_BYTES.to_string()), "{text}");
        assert!((text.len() as u64) < MAX_SHIPPED_BYTES);
    }

    #[test]
    fn the_encoded_length_bounds_the_serialized_blob() {
        let blob = file(".pdo/artifacts/A/iter-1/out/x.bin", 1000 + 1);
        let json = serde_json::to_vec(&blob).unwrap().len() as u64;
        assert!(
            json <= encoded_len(&blob),
            "{json} > {}",
            encoded_len(&blob)
        );
    }
}
