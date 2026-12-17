//! The files a node's inputs and outputs are: which are tracked by git, which
//! were inherited from upstream, and what each one holds.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use pdo_runner::application::reads::Reads;

use super::*;

/// The output files of `node_id` at `iter` that git tracks **unmodified** in
/// the worktree holding `artifacts_dir` (#796), as absolute paths. PDO never
/// commits `.pdo/artifacts/` (ADR-0060), so a tracked artifact came in with the
/// checkout — a previous run's report, inherited through the source branch —
/// whatever its mtime says. A tracked file the working copy has since
/// **modified** (or deleted) is left out: the current execution rewrote it, so
/// "tracked" no longer means "came with the checkout" and the mtime gate takes
/// over (FP1d — the same port path is reused by every run of a pipeline).
/// Two `git ls-files` per call, asked of the Runner that holds the worktree
/// (CORE-387); an artifacts dir outside any repository (unit tests, a broken
/// worktree) yields the empty set, which leaves the mtime gate as the only
/// signal.
pub fn git_tracked_paths(
    reads: &dyn Reads,
    artifacts_dir: &Path,
    node_id: &str,
    iter: i64,
) -> HashSet<PathBuf> {
    let rel = format!("{node_id}/iter-{iter}");
    let Some(mut tracked) = reads.tracked_paths(artifacts_dir, &rel, false) else {
        return HashSet::new();
    };
    if tracked.is_empty() {
        return tracked;
    }
    // `-m`: tracked paths whose working copy differs from the index (modified
    // or deleted). Without the verdict, be safe and trust nothing from git.
    let Some(modified) = reads.tracked_paths(artifacts_dir, &rel, true) else {
        return HashSet::new();
    };
    tracked.retain(|p| !modified.contains(p));
    tracked
}

/// Is `path` a previous execution's file rather than this one's (#796)? Yes
/// when git tracks it unmodified (see [`git_tracked_paths`]) or when its mtime predates
/// `not_before` — `None` when the execution start is unknown, leaving only the
/// git signal.
pub fn is_inherited(
    path: &Path,
    not_before: Option<chrono::DateTime<chrono::Utc>>,
    tracked: &HashSet<PathBuf>,
) -> bool {
    tracked.contains(path) || not_before.is_some_and(|start| predates(path, start))
}

pub(super) fn mark_inherited(
    artifacts_dir: &Path,
    files: &mut [FileInfo],
    not_before: Option<chrono::DateTime<chrono::Utc>>,
    tracked: &HashSet<PathBuf>,
) {
    if not_before.is_none() && tracked.is_empty() {
        return;
    }
    for f in files.iter_mut().filter(|f| f.exists) {
        f.inherited = is_inherited(&artifacts_dir.join(&f.path), not_before, tracked);
    }
}

pub(super) fn relative_path(artifacts_dir: &Path, abs_path: &Path) -> String {
    abs_path
        .strip_prefix(artifacts_dir)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| abs_path.to_string_lossy().to_string())
}

/// The non-image attachments of `_input/` as `FileInfo`s (#779) — the same
/// discovery the preamble's `## Input Files` uses, so the two never disagree.
pub(super) fn input_attachment_files(artifacts_dir: &Path) -> Vec<FileInfo> {
    let input_dir = artifacts_dir.join("_input");
    crate::application::node::prompt::discover_input_files(artifacts_dir)
        .iter()
        .map(|name| file_info(artifacts_dir, &input_dir.join(name)))
        .collect()
}

/// When the file at `path` was last written (its mtime), as RFC 3339 in UTC
/// with milliseconds. `None` for a missing file or an unreadable mtime.
pub(super) fn modified_at(path: &Path) -> Option<String> {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .map(|t| rfc3339_ms(chrono::DateTime::<chrono::Utc>::from(t)))
}

/// The wire form of a file date: RFC 3339, UTC, milliseconds.
fn rfc3339_ms(at: chrono::DateTime<chrono::Utc>) -> String {
    at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// A file cannot be produced after its iteration completed (the completion
/// guard requires it on disk): a later mtime is a copy date (a Run archived
/// before mtimes were kept, a file a provided Runner shipped back). Bring such
/// a date back to `completed_at`, the honest upper bound.
pub(super) fn clamp_to_completion(files: &mut [FileInfo], completed_at: Option<&str>) {
    let Some(done) = completed_at.and_then(|c| chrono::DateTime::parse_from_rfc3339(c).ok()) else {
        return;
    };
    for f in files.iter_mut() {
        let later = f
            .modified_at
            .as_deref()
            .and_then(|m| chrono::DateTime::parse_from_rfc3339(m).ok())
            .is_some_and(|m| m > done);
        if later {
            f.modified_at = Some(rfc3339_ms(done.with_timezone(&chrono::Utc)));
        }
    }
}

pub(super) fn file_info(artifacts_dir: &Path, path: &Path) -> FileInfo {
    let exists = path.exists();
    let size = if exists {
        std::fs::metadata(path).ok().map(|m| m.len())
    } else {
        None
    };
    FileInfo {
        path: relative_path(artifacts_dir, path),
        exists,
        size,
        frontmatter: None,
        inherited: false,
        modified_at: modified_at(path),
    }
}

pub(super) fn file_info_with_frontmatter(artifacts_dir: &Path, path: &Path) -> FileInfo {
    let exists = path.exists();
    let size = if exists {
        std::fs::metadata(path).ok().map(|m| m.len())
    } else {
        None
    };
    let frontmatter = if exists {
        pdo_pipeline::adapters::frontmatter_file::parse_frontmatter_from_file(path)
            .ok()
            .filter(|m| !m.is_empty())
            .map(|m| {
                m.into_iter()
                    .map(|(k, v)| {
                        let json_val = serde_yaml_to_json(&v);
                        (k, json_val)
                    })
                    .collect()
            })
    } else {
        None
    };
    FileInfo {
        path: relative_path(artifacts_dir, path),
        exists,
        size,
        frontmatter,
        inherited: false,
        modified_at: modified_at(path),
    }
}

pub(super) fn serde_yaml_to_json(v: &serde_yaml::Value) -> serde_json::Value {
    match v {
        serde_yaml::Value::Null => serde_json::Value::Null,
        serde_yaml::Value::Bool(b) => serde_json::Value::Bool(*b),
        serde_yaml::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                serde_json::Value::Number(i.into())
            } else if let Some(f) = n.as_f64() {
                serde_json::Number::from_f64(f)
                    .map(serde_json::Value::Number)
                    .unwrap_or(serde_json::Value::Null)
            } else {
                serde_json::Value::Null
            }
        }
        serde_yaml::Value::String(s) => serde_json::Value::String(s.clone()),
        serde_yaml::Value::Sequence(seq) => {
            serde_json::Value::Array(seq.iter().map(serde_yaml_to_json).collect())
        }
        serde_yaml::Value::Mapping(map) => {
            let obj: serde_json::Map<String, serde_json::Value> = map
                .iter()
                .filter_map(|(k, v)| k.as_str().map(|s| (s.to_string(), serde_yaml_to_json(v))))
                .collect();
            serde_json::Value::Object(obj)
        }
        serde_yaml::Value::Tagged(tagged) => serde_yaml_to_json(&tagged.value),
    }
}

/// The images of a port folder, and the notes of those that stayed on the
/// provided Runner (CORE-504): the user sees why one is not here.
pub(super) fn list_image_files(artifacts_dir: &Path, port_dir: &Path) -> Vec<FileInfo> {
    list_port_files(
        artifacts_dir,
        port_dir,
        crate::application::node::outputs::image_or_its_note,
    )
}

/// The output file at `path`, or, when it stayed on the provided Runner
/// (CORE-504), the note that stands in its place; then the notes of the
/// other files of its folder that stayed there (CORE-545), so the panel says
/// what PDO did not receive.
pub(super) fn output_file_and_notes(
    artifacts_dir: &Path,
    path: &Path,
    read: fn(&Path, &Path) -> FileInfo,
) -> Vec<FileInfo> {
    let note = crate::domain::blackboard::note_path_of(path);
    let main = if !path.exists() && note.is_file() {
        file_info(artifacts_dir, &note)
    } else {
        read(artifacts_dir, path)
    };
    let mut files = vec![main];
    if let Some(dir) = path.parent() {
        files.extend(list_port_files(artifacts_dir, dir, |p| {
            p != note && crate::domain::blackboard::noted_file(p).is_some()
        }));
    }
    files
}

/// The regular files of a port folder that `keep` accepts, sorted by path; a
/// missing folder lists none.
pub(super) fn list_port_files(
    artifacts_dir: &Path,
    port_dir: &Path,
    keep: impl Fn(&Path) -> bool,
) -> Vec<FileInfo> {
    let Ok(entries) = std::fs::read_dir(port_dir) else {
        return vec![];
    };
    let mut files: Vec<FileInfo> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().ok().is_some_and(|ft| ft.is_file()) && keep(&e.path()))
        .map(|e| {
            let path = e.path();
            let size = std::fs::metadata(&path).ok().map(|m| m.len());
            FileInfo {
                path: relative_path(artifacts_dir, &path),
                exists: true,
                size,
                frontmatter: None,
                inherited: false,
                modified_at: modified_at(&path),
            }
        })
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}
