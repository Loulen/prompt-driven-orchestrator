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
    note(
        path,
        len,
        &format!(
            "is over the {MAX_SHIPPED_BYTES}-byte limit (8 MiB) of what crosses the runner link \
             (ADR-0114 §29)"
        ),
    )
}

/// How many encoded bytes the files of one message carry at most when they
/// cannot be split over several (a completion, a Fin de nœud): the rest
/// stays on the Runner, a note in its place. Past
/// [`MAX_FRAME_BYTES`](super::contract::wire::MAX_FRAME_BYTES), the frame
/// would break the whole link of the Runner, and a completion, a reliable
/// event sent again at each opening, would break it again and again. A file
/// that may be shipped ([`MAX_SHIPPED_BYTES`], 8 MiB, ~10.7 MiB in base64)
/// still fits alone, and 4 MiB stay for the message around the files.
pub const SHIPPED_TOTAL_BUDGET_BYTES: u64 = 12 * 1024 * 1024;

/// `blobs` within `budget` encoded bytes: the files that do not fit leave a
/// note in their place ([`over_budget_note`]). The ones `deferred` names go
/// after the others, and within each group the smallest first, so that the
/// most files cross; folders and links always do (they weigh their path).
pub fn within_budget(
    blobs: Vec<FileBlob>,
    budget: u64,
    deferred: impl Fn(&FileBlob) -> bool,
) -> Vec<FileBlob> {
    let mut order: Vec<usize> = (0..blobs.len()).collect();
    order.sort_by_key(|&i| (deferred(&blobs[i]), encoded_len(&blobs[i])));
    let mut kept = vec![false; blobs.len()];
    let mut spent = 0u64;
    for i in order {
        let blob = &blobs[i];
        if blob.dir || blob.link.is_some() {
            kept[i] = true;
            continue;
        }
        let len = encoded_len(blob);
        if spent + len <= budget {
            spent += len;
            kept[i] = true;
        }
    }
    blobs
        .into_iter()
        .zip(kept)
        .map(|(blob, kept)| {
            if kept {
                blob
            } else {
                over_budget_note(&blob.path, blob.bytes.len() as u64, budget)
            }
        })
        .collect()
}

/// The note for the file at `path` (`len` bytes) that stayed on the sending
/// end because the files of its message were over `budget` together.
pub fn over_budget_note(path: &str, len: u64, budget: u64) -> FileBlob {
    note(
        path,
        len,
        &format!(
            "did not fit in the {budget} encoded bytes the files of one message carry across the \
             runner link, with the other files of its iteration (ADR-0114 §29)"
        ),
    )
}

fn note(path: &str, len: u64, why: &str) -> FileBlob {
    let name = path.rsplit('/').next().unwrap_or(path);
    let text = format!(
        "# `{name}` stayed on the Runner\n\n\
         This file ({len} bytes) {why}: it was not shipped. It is still on the Runner's disk, at \
         `{path}` in the Run's workspace.\n"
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
    fn files_over_the_total_budget_leave_notes_the_deferred_ones_first() {
        let blobs = vec![
            file("out/output.md", 1000),
            file("live/a.mp4", 5 * MIB),
            file("live/b.mp4", 2 * MIB),
            file("out/capture.png", 3 * MIB),
            FileBlob {
                dir: true,
                ..file("live/empty", 0)
            },
        ];
        let is_live = |b: &FileBlob| b.path.starts_with("live/");
        let shipped = within_budget(blobs, SHIPPED_TOTAL_BUDGET_BYTES, is_live);
        let paths: Vec<&str> = shipped.iter().map(|b| b.path.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "out/output.md",
                "live/a.mp4.not-shipped.md",
                "live/b.mp4",
                "out/capture.png",
                "live/empty",
            ],
            "the outputs first, then the smallest live file that still fits; order kept"
        );
        let size: u64 = shipped.iter().map(encoded_len).sum();
        assert!(size <= SHIPPED_TOTAL_BUDGET_BYTES, "{size} bytes shipped");
        let text = String::from_utf8(shipped[1].bytes.clone()).unwrap();
        assert!(text.contains(&(5 * MIB).to_string()), "{text}");
        assert!(
            text.contains(&SHIPPED_TOTAL_BUDGET_BYTES.to_string()),
            "{text}"
        );
    }

    #[test]
    fn eighteen_mib_of_captures_fit_in_one_frame_once_budgeted() {
        // The orchestrator of 2026-12-11 (Ippon): 99 files, 18 MB of videos and
        // captures in `live/`, a completion of ~22 MB in base64.
        let mut blobs = vec![file("Deliverable/output.md", 3000)];
        blobs.extend((0..17).map(|i| file(&format!("live/review/s{i:02}.jpg"), 300 * 1024)));
        blobs.push(file("live/review/story/story-journey.mp4", 5_237_851));
        blobs.push(file("live/review/story2/story-journey.mp4", 2_229_528));
        blobs.push(file("live/review/clip.webm", 5_400_000));
        let before: u64 = blobs.iter().map(encoded_len).sum();
        assert!(before > crate::domain::contract::wire::MAX_FRAME_BYTES);
        let shipped = within_budget(blobs, SHIPPED_TOTAL_BUDGET_BYTES, |b| {
            b.path.starts_with("live/")
        });
        let after: u64 = shipped.iter().map(encoded_len).sum();
        assert!(after <= SHIPPED_TOTAL_BUDGET_BYTES, "{after} bytes");
        assert_eq!(shipped.len(), 21, "every file is there, shipped or noted");
        assert_eq!(shipped[0].path, "Deliverable/output.md");
    }

    #[test]
    fn nothing_is_noted_when_everything_fits() {
        let blobs = vec![file("a", 10), file("b", MIB)];
        let shipped = within_budget(blobs.clone(), SHIPPED_TOTAL_BUDGET_BYTES, |_| false);
        assert_eq!(shipped, blobs);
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
