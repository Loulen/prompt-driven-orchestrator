//! Files and git across the link (CORE-388): what one end ships the other
//! ([`FileBlob`]s: inputs, outputs, delivered skills, transcripts) and the git
//! moves of a cloned workspace (push, fetch, fast-forward). Shared by the
//! daemon's end ([`super::remote`]) and the `pdo runner` mode
//! ([`super::runner_mode`]).

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{bail, Context};
use tracing::warn;

mod git;
pub use git::{
    delete_remote_branch, fetch_branch, follow_branch, git, push_branch, push_url, secondary_url,
};

use crate::domain::contract::FileBlob;

use crate::domain::seed_batches::{
    not_shipped_note, one_message, MAX_SHIPPED_BYTES, NOT_SHIPPED_SUFFIX,
    SHIPPED_TOTAL_BUDGET_BYTES,
};

/// Every file under `dir` (recursively), as blobs whose path is relative to
/// `root`. A symbolic link travels as one, `overwrite` says whether the
/// receiver replaces a file it already has (`overwrite_when` decides per
/// path relative to `dir`).
pub fn collect(root: &Path, dir: &Path, overwrite_when: &dyn Fn(&Path) -> bool) -> Vec<FileBlob> {
    let mut blobs = Vec::new();
    collect_into(root, dir, dir, overwrite_when, false, &mut blobs);
    blobs
}

/// Like [`collect`], but a file too large to ship leaves a note in its
/// place ([`not_shipped_note`]), so the user sees an output that stayed on
/// the Runner (ADR-0114 §29).
pub fn collect_noting_unshipped(root: &Path, dir: &Path) -> Vec<FileBlob> {
    let mut blobs = Vec::new();
    collect_into(root, dir, dir, &|_| true, true, &mut blobs);
    blobs
}

/// The outputs of the iteration in `dir` and `transcripts`, as one message
/// ships them the daemon (a completion, a Fin de nœud): within
/// [`SHIPPED_TOTAL_BUDGET_BYTES`] together ([`one_message`]), so that its
/// frame never breaks the link. An output left on the Runner leaves its
/// note; a transcript left is logged.
pub fn shipped_in_one_message(
    root: &Path,
    dir: &Path,
    transcripts: Vec<FileBlob>,
) -> (Vec<FileBlob>, Vec<FileBlob>) {
    let outputs = collect_noting_unshipped(root, dir);
    let live = dir.join("live");
    let live = live.strip_prefix(root).unwrap_or(&live);
    let message = one_message(outputs, live, transcripts, SHIPPED_TOTAL_BUDGET_BYTES);
    if !message.outputs_left.is_empty() {
        warn!(
            "{}: over the {SHIPPED_TOTAL_BUDGET_BYTES} bytes one message carries across the \
             runner link, {} output(s) stay on the Runner, a note in their place: {}",
            dir.display(),
            message.outputs_left.len(),
            message.outputs_left.join(", ")
        );
    }
    if !message.transcripts_left.is_empty() {
        warn!(
            "{}: over the {SHIPPED_TOTAL_BUDGET_BYTES} bytes one message carries across the \
             runner link, {} transcript(s) stay on the Runner: {}",
            dir.display(),
            message.transcripts_left.len(),
            message.transcripts_left.join(", ")
        );
    }
    (message.outputs, message.transcripts)
}

fn collect_into(
    root: &Path,
    base: &Path,
    dir: &Path,
    overwrite_when: &dyn Fn(&Path) -> bool,
    note_unshipped: bool,
    out: &mut Vec<FileBlob>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel_to_base = path.strip_prefix(base).unwrap_or(rel);
        if meta.file_type().is_symlink() {
            if let Ok(target) = std::fs::read_link(&path) {
                out.push(FileBlob {
                    path: rel.to_string_lossy().to_string(),
                    bytes: Vec::new(),
                    gzip: false,
                    link: Some(target.to_string_lossy().to_string()),
                    overwrite: overwrite_when(rel_to_base),
                    dir: false,
                });
            }
        } else if meta.is_dir() {
            out.push(FileBlob {
                path: rel.to_string_lossy().to_string(),
                bytes: Vec::new(),
                gzip: false,
                link: None,
                overwrite: false,
                dir: true,
            });
            collect_into(root, base, &path, overwrite_when, note_unshipped, out);
        } else if meta.is_file() {
            if too_large_to_ship(&path, meta.len()) {
                if note_unshipped {
                    out.push(not_shipped_note(&rel.to_string_lossy(), meta.len()));
                }
                continue;
            }
            match std::fs::read(&path) {
                Ok(bytes) => out.push(FileBlob {
                    path: rel.to_string_lossy().to_string(),
                    bytes,
                    gzip: false,
                    link: None,
                    overwrite: overwrite_when(rel_to_base),
                    dir: false,
                }),
                Err(e) => warn!("cannot read {} to ship it: {e}", path.display()),
            }
        }
    }
}

/// Whether a file of `len` bytes stays on this end (logged, ADR-0114 §29).
fn too_large_to_ship(path: &Path, len: u64) -> bool {
    let too_large = len > MAX_SHIPPED_BYTES;
    if too_large {
        warn!(
            "{} ({len} bytes) is too large to ship to the other end of the runner link \
             (limit {MAX_SHIPPED_BYTES} bytes): not shipped",
            path.display()
        );
    }
    too_large
}

/// One file (or a directory, recursively, links followed) as blobs relative
/// to `root`: what provisioning copied into a worktree.
pub fn collect_dereferenced(root: &Path, path: &Path) -> Vec<FileBlob> {
    let Ok(meta) = std::fs::metadata(path) else {
        return Vec::new();
    };
    if meta.is_dir() {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
            out.extend(collect_dereferenced(root, &entry.path()));
        }
        return out;
    }
    let Ok(rel) = path.strip_prefix(root) else {
        return Vec::new();
    };
    if too_large_to_ship(path, meta.len()) {
        return Vec::new();
    }
    match std::fs::read(path) {
        // Checked again: the file may have grown since its metadata.
        Ok(bytes) if (bytes.len() as u64) <= MAX_SHIPPED_BYTES => vec![FileBlob {
            path: rel.to_string_lossy().to_string(),
            bytes,
            gzip: false,
            link: None,
            overwrite: false,
            dir: false,
        }],
        _ => Vec::new(),
    }
}

/// A file as one compressed blob named `name`.
pub fn gzip_blob(path: &Path, name: &str) -> Option<FileBlob> {
    let bytes = std::fs::read(path).ok()?;
    Some(FileBlob {
        path: name.to_string(),
        bytes: gzip(&bytes),
        gzip: true,
        link: None,
        overwrite: true,
        dir: false,
    })
}

/// Write `blobs` under `root`: a missing file always, an existing one only
/// when the blob says so. A path escaping `root` is refused.
pub fn write_all(root: &Path, blobs: &[FileBlob]) -> anyhow::Result<usize> {
    let mut written = 0;
    for blob in blobs {
        let rel = safe_relative(&blob.path)?;
        let dest = root.join(rel);
        if blob.dir {
            std::fs::create_dir_all(&dest).with_context(|| format!("create {}", dest.display()))?;
            continue;
        }
        let exists = std::fs::symlink_metadata(&dest).is_ok();
        if exists && !blob.overwrite {
            continue;
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create {}", parent.display()))?;
        }
        if let Some(target) = &blob.link {
            if exists {
                let _ = std::fs::remove_file(&dest);
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(target, &dest)
                .with_context(|| format!("link {}", dest.display()))?;
        } else {
            let bytes = content(blob)?;
            if exists && std::fs::symlink_metadata(&dest).is_ok_and(|m| m.is_symlink()) {
                let _ = std::fs::remove_file(&dest);
            }
            write_whole(&dest, &bytes)?;
        }
        written += 1;
    }
    Ok(written)
}

/// The bytes `blob` carries.
fn content(blob: &FileBlob) -> anyhow::Result<Vec<u8>> {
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

const ASIDE_SUFFIX: &str = ".part";

/// Whether `path` names a file [`write_whole`] is still writing: a pruning of
/// the same folder, run by a concurrent write, must leave it alone, or the
/// write's rename finds nothing to rename.
pub fn is_aside(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.') && n.ends_with(ASIDE_SUFFIX))
}

/// Write `bytes` to `dest` whole: aside first (a hidden sibling a reader
/// leaves out), then renamed onto it, so that nobody reads it half-written.
fn write_whole(dest: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // One name per write: two writes of `dest` at once each rename their own.
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let aside = dest.with_file_name(format!(".{name}.{}-{n}{ASIDE_SUFFIX}", std::process::id()));
    std::fs::write(&aside, bytes).with_context(|| format!("write {}", aside.display()))?;
    std::fs::rename(&aside, dest).map_err(|e| {
        let _ = std::fs::remove_file(&aside);
        anyhow::anyhow!("write {}: {e}", dest.display())
    })
}

/// Remove the file `path` (relative to `within`, itself relative to `root`)
/// a Runner said is gone: never outside `within`, never through a link, never
/// a directory. A file already missing is no error.
pub fn remove_confined(root: &Path, within: &Path, path: &str) -> anyhow::Result<()> {
    let rel = within.join(safe_relative(path)?);
    let mut at = root.to_path_buf();
    for component in rel.components() {
        at.push(component);
        match std::fs::symlink_metadata(&at) {
            Ok(m) if m.file_type().is_symlink() => {
                bail!("refusing to remove through the link {}", at.display())
            }
            Ok(_) => {}
            Err(_) => return Ok(()),
        }
    }
    if std::fs::symlink_metadata(&at).is_ok_and(|m| m.is_file()) {
        std::fs::remove_file(&at).with_context(|| format!("remove {}", at.display()))?;
    }
    Ok(())
}

/// Write what a Runner sent the daemon under `root`, confined to `within`
/// (relative to `root`): a Runner is not trusted with the daemon's disk.
/// A link is left out; a path outside `within` or one passing through a
/// symbolic link is refused, and nothing of the batch is written.
pub fn write_confined(root: &Path, within: &Path, blobs: &[FileBlob]) -> anyhow::Result<usize> {
    let blobs: Vec<FileBlob> = blobs
        .iter()
        .filter(|blob| {
            if blob.link.is_some() {
                warn!("a link a Runner shipped is left out: {}", blob.path);
            }
            blob.link.is_none()
        })
        .cloned()
        .collect();
    for blob in &blobs {
        if !safe_relative(&blob.path)?.starts_with(within) {
            bail!(
                "refusing a file a Runner shipped outside {}: {}",
                within.display(),
                blob.path
            );
        }
        confined(root, &blob.path)?;
    }
    write_all(root, &blobs)
}

/// `blobs` a Runner shipped, but a note that a file stayed on the Runner
/// ([`NOT_SHIPPED_SUFFIX`]) for a file `root` already holds becomes that
/// file, kept as it is: a completion and a Fin de nœud of different budgets,
/// or the live relay before them, may have brought it already, and the
/// daemon would show the file beside a note saying it is missing.
pub fn held_instead_of_notes(root: &Path, blobs: &[FileBlob]) -> Vec<FileBlob> {
    blobs
        .iter()
        .map(|blob| {
            let held = blob
                .path
                .strip_suffix(NOT_SHIPPED_SUFFIX)
                .filter(|_| !blob.dir && blob.link.is_none())
                .filter(|file| {
                    confined(root, file)
                        .is_ok_and(|at| std::fs::symlink_metadata(at).is_ok_and(|m| m.is_file()))
                });
            match held {
                Some(file) => FileBlob {
                    path: file.to_string(),
                    bytes: Vec::new(),
                    gzip: false,
                    link: None,
                    overwrite: false,
                    dir: false,
                },
                None => blob.clone(),
            }
        })
        .collect()
}

/// `rel` under `root`, refused when it escapes `root` or passes through a
/// symbolic link: where a Runner may write in the daemon's disk.
pub(crate) fn confined(root: &Path, rel: &str) -> anyhow::Result<PathBuf> {
    let rel = safe_relative(rel)?;
    let mut at = root.to_path_buf();
    for component in rel.components() {
        at.push(component);
        if std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
            bail!(
                "refusing to write through the link {} a Runner named",
                at.display()
            );
        }
    }
    Ok(at)
}

/// `bytes` gzip-compressed.
pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    // Writing into a Vec does not fail.
    let _ = encoder.write_all(bytes);
    encoder.finish().unwrap_or_default()
}

/// A path the other end named, relative and never above its root.
pub(crate) fn safe_relative(path: &str) -> anyhow::Result<PathBuf> {
    let p = Path::new(path);
    if p.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        bail!("refusing a shipped path outside its root: {path}");
    }
    Ok(p.to_path_buf())
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn a_file_over_the_shipped_limit_is_left_out_and_the_others_collected() {
        let from = tempfile::tempdir().unwrap();
        let dir = from.path().join("a");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("small.md"), "kept").unwrap();
        let big = std::fs::File::create(dir.join("big.bin")).unwrap();
        big.set_len(MAX_SHIPPED_BYTES + 1024 * 1024).unwrap();
        let blobs = collect(from.path(), &dir, &|_| false);
        let paths: Vec<&str> = blobs.iter().map(|b| b.path.as_str()).collect();
        assert_eq!(paths, vec!["a/small.md"]);
        assert!(collect_dereferenced(from.path(), &dir.join("big.bin")).is_empty());
    }

    #[test]
    fn an_output_over_the_shipped_limit_leaves_a_note_in_its_place() {
        let from = tempfile::tempdir().unwrap();
        let dir = from.path().join("out");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("output.md"), "kept").unwrap();
        let big = std::fs::File::create(dir.join("walkthrough.gif")).unwrap();
        big.set_len(MAX_SHIPPED_BYTES + 1).unwrap();
        let mut paths: Vec<String> = collect_noting_unshipped(from.path(), &dir)
            .into_iter()
            .map(|b| b.path)
            .collect();
        paths.sort();
        assert_eq!(
            paths,
            vec!["out/output.md", "out/walkthrough.gif.not-shipped.md"]
        );
    }

    #[test]
    fn outputs_over_the_total_budget_leave_notes_live_ones_first() {
        let from = tempfile::tempdir().unwrap();
        let dir = from.path().join("ws/.pdo/artifacts/n/iter-1");
        std::fs::create_dir_all(dir.join("Deliverable")).unwrap();
        std::fs::create_dir_all(dir.join("live/review")).unwrap();
        std::fs::write(dir.join("Deliverable/output.md"), "done").unwrap();
        // Under the per-file limit each, over the total together.
        for (name, mib) in [("a.mp4", 6), ("b.mp4", 7)] {
            std::fs::write(
                dir.join("live/review").join(name),
                vec![1u8; mib * 1024 * 1024],
            )
            .unwrap();
        }
        let (shipped, _) = shipped_in_one_message(from.path(), &dir, Vec::new());
        let size: u64 = shipped
            .iter()
            .map(crate::domain::seed_batches::encoded_len)
            .sum();
        assert!(size <= SHIPPED_TOTAL_BUDGET_BYTES, "{size} bytes shipped");
        let mut paths: Vec<&str> = shipped.iter().map(|b| b.path.as_str()).collect();
        paths.sort();
        assert_eq!(
            paths,
            vec![
                "ws/.pdo/artifacts/n/iter-1/Deliverable",
                "ws/.pdo/artifacts/n/iter-1/Deliverable/output.md",
                "ws/.pdo/artifacts/n/iter-1/live",
                "ws/.pdo/artifacts/n/iter-1/live/review",
                "ws/.pdo/artifacts/n/iter-1/live/review/a.mp4",
                "ws/.pdo/artifacts/n/iter-1/live/review/b.mp4.not-shipped.md",
            ]
        );
    }

    #[test]
    fn a_note_for_a_file_already_held_keeps_the_file_and_writes_no_note() {
        let root = tempfile::tempdir().unwrap();
        let live = root.path().join("a/live");
        std::fs::create_dir_all(&live).unwrap();
        std::fs::write(live.join("clip.mp4"), "video").unwrap();
        let shipped = vec![
            not_shipped_note("a/live/clip.mp4", 5),
            not_shipped_note("a/live/other.mp4", 5),
        ];
        let blobs = held_instead_of_notes(root.path(), &shipped);
        assert_eq!(blobs[0].path, "a/live/clip.mp4");
        assert_eq!(blobs[1], shipped[1], "a note for a file not held stays");
        write_confined(root.path(), Path::new("a"), &blobs).unwrap();
        assert_eq!(
            std::fs::read_to_string(live.join("clip.mp4")).unwrap(),
            "video"
        );
        assert!(!live.join("clip.mp4.not-shipped.md").exists());
        assert!(live.join("other.mp4.not-shipped.md").is_file());
    }

    #[test]
    fn blobs_round_trip_with_their_links_and_compression() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let dir = from.path().join("a");
        std::fs::create_dir_all(dir.join("_input")).unwrap();
        std::fs::write(dir.join("_input/output.md"), "prompt").unwrap();
        std::fs::write(dir.join("kept.md"), "from daemon").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("kept.md", dir.join("link")).unwrap();
        let mut blobs = collect(from.path(), &dir, &|rel| rel.starts_with("_input"));
        blobs.push(gzip_blob(&dir.join("kept.md"), "t/one.jsonl").unwrap());

        std::fs::create_dir_all(to.path().join("a")).unwrap();
        std::fs::write(to.path().join("a/kept.md"), "on runner").unwrap();
        write_all(to.path(), &blobs).unwrap();
        assert_eq!(
            std::fs::read_to_string(to.path().join("a/_input/output.md")).unwrap(),
            "prompt"
        );
        assert_eq!(
            std::fs::read_to_string(to.path().join("a/kept.md")).unwrap(),
            "on runner",
            "an existing file is kept unless the blob overwrites"
        );
        assert_eq!(
            std::fs::read_to_string(to.path().join("t/one.jsonl")).unwrap(),
            "from daemon"
        );
        #[cfg(unix)]
        assert_eq!(
            std::fs::read_link(to.path().join("a/link")).unwrap(),
            PathBuf::from("kept.md")
        );
    }

    #[test]
    fn what_a_runner_ships_stays_where_it_may_write() {
        let root = tempfile::tempdir().unwrap();
        let within = Path::new(".pdo/runs/r/worktree/.pdo/artifacts");
        let blob = |path: &str, link: Option<&str>| FileBlob {
            path: path.into(),
            bytes: b"x".to_vec(),
            gzip: false,
            link: link.map(String::from),
            overwrite: true,
            dir: false,
        };
        let ok = blob(".pdo/runs/r/worktree/.pdo/artifacts/n/iter-1/out.md", None);
        assert_eq!(write_confined(root.path(), within, &[ok]).unwrap(), 1);
        let hook = blob(".git/hooks/post-checkout", None);
        assert!(write_confined(root.path(), within, &[hook]).is_err());
        let link = blob(".pdo/runs/r/worktree/.pdo/artifacts/n/x", Some("/home"));
        assert_eq!(write_confined(root.path(), within, &[link]).unwrap(), 0);
        assert!(!root.path().join(within).join("n/x").exists());
        #[cfg(unix)]
        {
            let planted = root.path().join(within).join("planted");
            std::os::unix::fs::symlink("/tmp", &planted).unwrap();
            let through = blob(".pdo/runs/r/worktree/.pdo/artifacts/planted/evil", None);
            assert!(write_confined(root.path(), within, &[through]).is_err());
        }
    }

    #[test]
    fn the_file_a_write_puts_aside_is_known_as_such() {
        let dest = Path::new("a/out/output.md");
        let aside = dest.with_file_name(format!(".output.md.42-7{ASIDE_SUFFIX}"));
        assert!(is_aside(&aside));
        assert!(!is_aside(dest));
        assert!(!is_aside(Path::new("a/out/notes.part")));
    }

    #[test]
    fn a_file_written_again_is_replaced_whole_and_leaves_nothing_aside() {
        let root = tempfile::tempdir().unwrap();
        let blob = |text: &str| FileBlob {
            path: "live/status.md".into(),
            bytes: text.as_bytes().to_vec(),
            gzip: false,
            link: None,
            overwrite: true,
            dir: false,
        };
        write_all(root.path(), &[blob("one")]).unwrap();
        write_all(root.path(), &[blob("two")]).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.path().join("live/status.md")).unwrap(),
            "two"
        );
        let names: Vec<String> = std::fs::read_dir(root.path().join("live"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["status.md"]);
    }

    #[test]
    fn writes_of_the_same_file_at_once_all_land() {
        // A completion relay and a Fin de nœud mirror the same output together.
        let root = tempfile::tempdir().unwrap();
        let blob = FileBlob {
            path: "out/output.md".into(),
            bytes: b"report".to_vec(),
            gzip: false,
            link: None,
            overwrite: true,
            dir: false,
        };
        std::thread::scope(|scope| {
            let writers: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        (0..50).try_for_each(|_| {
                            write_all(root.path(), std::slice::from_ref(&blob)).map(drop)
                        })
                    })
                })
                .collect();
            for writer in writers {
                writer.join().unwrap().unwrap();
            }
        });
    }

    #[test]
    fn a_file_said_gone_is_removed_only_within_its_folder() {
        let root = tempfile::tempdir().unwrap();
        let within = Path::new("a/live");
        std::fs::create_dir_all(root.path().join(within)).unwrap();
        std::fs::write(root.path().join("a/live/old.md"), "x").unwrap();
        std::fs::write(root.path().join("a/kept.md"), "x").unwrap();
        remove_confined(root.path(), within, "old.md").unwrap();
        assert!(!root.path().join("a/live/old.md").exists());
        assert!(remove_confined(root.path(), within, "../kept.md").is_err());
        assert!(root.path().join("a/kept.md").exists());
        remove_confined(root.path(), within, "never.md").unwrap();
    }

    #[test]
    fn a_path_escaping_its_root_is_refused() {
        let to = tempfile::tempdir().unwrap();
        let blob = FileBlob {
            path: "../evil".into(),
            bytes: b"x".to_vec(),
            gzip: false,
            link: None,
            overwrite: true,
            dir: false,
        };
        assert!(write_all(to.path(), &[blob]).is_err());
    }
}
