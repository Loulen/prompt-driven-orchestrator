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
            "is over the {} a file can weigh to be sent from the Runner to PDO",
            megabytes(MAX_SHIPPED_BYTES)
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

/// What one message ships (a completion, a Fin de nœud), once its files fit
/// in [`SHIPPED_TOTAL_BUDGET_BYTES`] together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OneMessage {
    /// The iteration's outputs, in their order: a file that did not fit
    /// leaves its note ([`over_budget_note`]) in its place.
    pub outputs: Vec<FileBlob>,
    /// The transcripts that fit, in their order; the others stay on the
    /// Runner, said in `transcripts_left`.
    pub transcripts: Vec<FileBlob>,
    /// The paths of the outputs that did not fit.
    pub outputs_left: Vec<String>,
    /// The paths of the transcripts that did not fit.
    pub transcripts_left: Vec<String>,
}

/// The outputs of an iteration (`live` its `live/` folder, relative like
/// their paths) and the transcripts of its Tentative, within `budget`
/// encoded bytes together. They cross in this order, the smallest first
/// within each rank so that the most files cross: the outputs out of `live/`
/// (what the next nodes read) and the notes already there, the main
/// transcript, the subagents' transcripts, then the files of `live/` (the
/// daemon already holds them from the live relay, ADR-0114 §29). Folders
/// and links always cross: they weigh their path. The notes count in the
/// budget: they are many when `live/` holds thousands of small files.
pub(crate) fn one_message(
    outputs: Vec<FileBlob>,
    live: &std::path::Path,
    transcripts: Vec<FileBlob>,
    budget: u64,
) -> OneMessage {
    let output_rank = |blob: &FileBlob| {
        let noted = blob.path.ends_with(NOT_SHIPPED_SUFFIX);
        if !noted && std::path::Path::new(&blob.path).starts_with(live) {
            3
        } else {
            0
        }
    };
    // `claude`'s subagents are under `<session>/`; the main transcript, and
    // `pi`'s, at the top.
    let transcript_rank = |blob: &FileBlob| if blob.path.contains('/') { 2 } else { 1 };
    let ranks: Vec<u8> = outputs
        .iter()
        .map(output_rank)
        .chain(transcripts.iter().map(transcript_rank))
        .collect();
    let notes: Vec<u64> = outputs
        .iter()
        .map(|blob| {
            if blob.dir || blob.link.is_some() {
                0
            } else {
                encoded_len(&over_budget_note(
                    &blob.path,
                    blob.bytes.len() as u64,
                    budget,
                ))
            }
        })
        .chain(transcripts.iter().map(|_| 0))
        .collect();
    let all: Vec<&FileBlob> = outputs.iter().chain(transcripts.iter()).collect();
    let kept = fits(&all, &ranks, &notes, budget);
    let (kept_outputs, kept_transcripts) = kept.split_at(outputs.len());
    let mut message = OneMessage {
        outputs: Vec::with_capacity(outputs.len()),
        transcripts: Vec::with_capacity(transcripts.len()),
        outputs_left: Vec::new(),
        transcripts_left: Vec::new(),
    };
    for (blob, kept) in outputs.into_iter().zip(kept_outputs) {
        if *kept {
            message.outputs.push(blob);
        } else {
            message.outputs.push(over_budget_note(
                &blob.path,
                blob.bytes.len() as u64,
                budget,
            ));
            message.outputs_left.push(blob.path);
        }
    }
    for (blob, kept) in transcripts.into_iter().zip(kept_transcripts) {
        if *kept {
            message.transcripts.push(blob);
        } else {
            message.transcripts_left.push(blob.path);
        }
    }
    message
}

/// Which of `blobs` fit in `budget` encoded bytes together, the lowest
/// `ranks` first and the smallest first within a rank, with the note each
/// one left out costs in its place (`notes`): the notes are reserved first,
/// and a file kept gives its note's room back.
fn fits(blobs: &[&FileBlob], ranks: &[u8], notes: &[u64], budget: u64) -> Vec<bool> {
    let mut order: Vec<usize> = (0..blobs.len()).collect();
    order.sort_by_key(|&i| (ranks[i], encoded_len(blobs[i])));
    let mut kept = vec![false; blobs.len()];
    let mut spent = 0u64;
    let mut reserved: u64 = notes.iter().sum();
    for i in order {
        let blob = blobs[i];
        let len = encoded_len(blob);
        let always = blob.dir || blob.link.is_some();
        if always || spent + len + reserved - notes[i] <= budget {
            spent += len;
            reserved -= notes[i];
            kept[i] = true;
        }
    }
    kept
}

/// The note for the file at `path` (`len` bytes) that stayed on the sending
/// end because the files of its message were over `budget` together.
pub(crate) fn over_budget_note(path: &str, len: u64, budget: u64) -> FileBlob {
    note(
        path,
        len,
        &format!(
            "did not fit, with the other files of its iteration, in the {} the Runner sends PDO \
             at once (about {} of files)",
            megabytes(budget),
            megabytes(budget / 4 * 3)
        ),
    )
}

/// `bytes` for a reader: `8 MB`, `4.5 MB`, `120 KB`.
pub(crate) fn megabytes(bytes: u64) -> String {
    if bytes < 1024 * 1024 {
        return format!("{} KB", bytes.div_ceil(1024));
    }
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb.fract() == 0.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{mb:.1} MB")
    }
}

fn note(path: &str, len: u64, why: &str) -> FileBlob {
    let name = path.rsplit('/').next().unwrap_or(path);
    let size = megabytes(len);
    let text = format!(
        "# `{name}` stayed on the Runner\n\n\
         This file ({size}) {why}: PDO did not receive it. It is still on the Runner's disk, at \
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
        assert!(text.contains("(11.4 MB)"), "{text}");
        assert!(text.contains("over the 8 MB"), "{text}");
        assert!(
            !text.contains("ADR"),
            "no internal reference for the reader: {text}"
        );
        assert!((text.len() as u64) < MAX_SHIPPED_BYTES);
    }

    #[test]
    fn a_note_over_budget_says_how_much_crosses_in_words_a_reader_reads() {
        let note = over_budget_note(
            "live/review/clip.mp4",
            4_500_000,
            SHIPPED_TOTAL_BUDGET_BYTES,
        );
        let text = String::from_utf8(note.bytes).unwrap();
        assert!(text.contains("(4.3 MB)"), "{text}");
        assert!(
            text.contains("in the 12 MB the Runner sends PDO at once (about 9 MB of files)"),
            "{text}"
        );
        assert!(!text.contains("ADR") && !text.contains("encoded"), "{text}");
    }

    #[test]
    fn sizes_read_in_kilobytes_then_megabytes() {
        assert_eq!(megabytes(300), "1 KB");
        assert_eq!(megabytes(8 * 1024 * 1024), "8 MB");
        assert_eq!(megabytes(4_500_000), "4.3 MB");
    }

    fn outputs_only(outputs: Vec<FileBlob>) -> OneMessage {
        one_message(
            outputs,
            std::path::Path::new("live"),
            Vec::new(),
            SHIPPED_TOTAL_BUDGET_BYTES,
        )
    }

    fn size(blobs: &[FileBlob]) -> u64 {
        blobs.iter().map(encoded_len).sum()
    }

    #[test]
    fn files_over_the_total_budget_leave_notes_the_live_ones_first() {
        let message = outputs_only(vec![
            file("out/output.md", 1000),
            file("live/a.mp4", 5 * MIB),
            file("live/b.mp4", 2 * MIB),
            file("out/capture.png", 3 * MIB),
            FileBlob {
                dir: true,
                ..file("live/empty", 0)
            },
        ]);
        let paths: Vec<&str> = message.outputs.iter().map(|b| b.path.as_str()).collect();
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
        assert_eq!(message.outputs_left, vec!["live/a.mp4"]);
        assert!(size(&message.outputs) <= SHIPPED_TOTAL_BUDGET_BYTES);
        let text = String::from_utf8(message.outputs[1].bytes.clone()).unwrap();
        assert!(text.contains("(5 MB)"), "{text}");
        assert!(text.contains("the 12 MB"), "{text}");
    }

    #[test]
    fn outputs_out_of_live_cross_before_live_ones_even_larger() {
        // The largest out of `live/` still goes before a small live file.
        let message = outputs_only(vec![
            file("live/s.jpg", MIB),
            file("Deliverable/big.zip", 8 * MIB),
            file("Deliverable/report.pdf", 1024),
        ]);
        assert_eq!(message.outputs_left, vec!["live/s.jpg"]);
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
        assert!(size(&blobs) > crate::domain::contract::wire::MAX_FRAME_BYTES);
        let message = outputs_only(blobs);
        assert!(size(&message.outputs) <= SHIPPED_TOTAL_BUDGET_BYTES);
        assert_eq!(
            message.outputs.len(),
            21,
            "every file is there, shipped or noted"
        );
        assert_eq!(message.outputs[0].path, "Deliverable/output.md");
        assert!(!message.outputs_left.is_empty());
    }

    #[test]
    fn a_fin_de_noeud_fits_its_transcripts_and_outputs_together() {
        // 12 MiB of outputs alone would fit; with 4 MiB of transcripts, the
        // whole message would not.
        let outputs = vec![
            file("w/iter-1/out/output.md", 1000),
            file("w/iter-1/out/data.bin", 4 * MIB),
            file("w/iter-1/live/a.mp4", 4 * MIB),
            file("w/iter-1/live/b.mp4", 3 * MIB),
        ];
        let transcripts = vec![
            file("sid.jsonl", 3 * MIB),
            file("sid/subagents/a.jsonl", MIB),
            file("sid/subagents/b.jsonl", 7 * MIB),
        ];
        let message = one_message(
            outputs,
            std::path::Path::new("w/iter-1/live"),
            transcripts,
            SHIPPED_TOTAL_BUDGET_BYTES,
        );
        assert!(
            size(&message.outputs) + size(&message.transcripts) <= SHIPPED_TOTAL_BUDGET_BYTES,
            "the whole message within the budget"
        );
        let shipped: Vec<&str> = message
            .transcripts
            .iter()
            .map(|b| b.path.as_str())
            .collect();
        assert_eq!(
            shipped,
            vec!["sid.jsonl", "sid/subagents/a.jsonl"],
            "the outputs out of live/, then the main transcript, then the smallest subagent's"
        );
        assert_eq!(message.transcripts_left, vec!["sid/subagents/b.jsonl"]);
        assert_eq!(
            message.outputs_left,
            vec!["w/iter-1/live/a.mp4", "w/iter-1/live/b.mp4"],
            "live/ last, after every transcript"
        );
        assert_eq!(message.outputs.len(), 4, "the left ones are noted");
    }

    #[test]
    fn the_notes_of_thousands_of_files_left_count_in_the_budget() {
        let mut blobs = vec![file("out/output.md", 1000)];
        blobs.extend((0..20_000).map(|i| file(&format!("live/frames/f{i:05}.png"), 1024)));
        let message = outputs_only(blobs);
        assert!(!message.outputs_left.is_empty());
        assert!(
            size(&message.outputs) <= SHIPPED_TOTAL_BUDGET_BYTES,
            "{} bytes, notes included",
            size(&message.outputs)
        );
        assert_eq!(message.outputs.len(), 20_001);
    }

    #[test]
    fn nothing_is_noted_when_everything_fits() {
        let blobs = vec![file("a", 10), file("live/b", MIB)];
        let transcripts = vec![file("sid.jsonl", MIB)];
        let message = one_message(
            blobs.clone(),
            std::path::Path::new("live"),
            transcripts.clone(),
            SHIPPED_TOTAL_BUDGET_BYTES,
        );
        assert_eq!(message.outputs, blobs);
        assert_eq!(message.transcripts, transcripts);
        assert!(message.outputs_left.is_empty() && message.transcripts_left.is_empty());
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
