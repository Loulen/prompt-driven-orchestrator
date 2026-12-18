//! The **Miroir des transcripts** of a Run on the embedded Runner (ADR draft
//! « l'archivage garde le Transcript », decision 1): the conversations of
//! the Run, copied from where their harness wrote them into its mirror,
//! laid out as the mirror of a provided Runner. The Transcript of a Run then
//! no longer depends on the harness's own retention (Claude Code deletes its
//! files after 30 days).
//!
//! One copy at a time on the daemon: two copies of one file never race, and
//! a Run sealed for its archive is never written again once its mirror is
//! kept then removed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use anyhow::Context;
use pdo_harness::adapters::transcripts::{conversation_dir_name, conversation_files};
use pdo_harness::claude_transcript::cc_project_dirname;
use pdo_harness::registry::{CLAUDE, COPILOT};

use crate::application::sandboxes::{
    mirror_transcripts_root, HarnessStores, MirrorRequest, TranscriptLocations,
};

/// The Runs being archived, held while a copy runs: no copy starts for one.
static SEALED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn sealed() -> MutexGuard<'static, Option<HashSet<String>>> {
    SEALED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Seal `run_id`'s mirror, once the copy running (if any) ended.
pub(super) fn seal(run_id: &str) {
    sealed()
        .get_or_insert_with(HashSet::new)
        .insert(run_id.to_string());
}

/// Copy what `request` names from `live`, where the embedded Runner's
/// harnesses wrote it, into the Run's mirror: every `claude` project folder
/// of the Run (its subagents, its Pipeline Manager's, under each root a
/// launch wrote in), and each pinned conversation of another harness. The
/// files written.
pub(super) fn copy(live: &TranscriptLocations, request: &MirrorRequest) -> anyhow::Result<usize> {
    let guard = sealed();
    if guard.as_ref().is_some_and(|s| s.contains(&request.run_id)) {
        return Ok(0);
    }
    let mirror = mirror_transcripts_root(&request.repo_root, &request.run_id);
    let mirrored = HarnessStores::from_home(&mirror);
    let mut written = 0;
    let prefix = format!("{}-", cc_project_dirname(&request.run_dir));
    let mut claude_roots = vec![live.projects_root.clone()];
    claude_roots.extend(request.claude_roots.iter().cloned());
    for root in &claude_roots {
        for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                written += copy_tree(&entry.path(), &mirror.join(entry.file_name()))?;
            }
        }
    }
    for query in &request.sessions {
        let (harness, Some(session_id)) = (query.harness.as_str(), query.session_id.as_deref())
        else {
            continue;
        };
        if harness == CLAUDE {
            continue;
        }
        let (from, into) = (
            live.stores.root_for(harness, &live.projects_root),
            mirrored.root_for(harness, &mirror),
        );
        if harness == COPILOT {
            written += copy_tree(&from.join(session_id), &into.join(session_id))?;
            continue;
        }
        let Some(folder) = conversation_dir_name(harness, &query.working_dir) else {
            continue;
        };
        for (path, rel) in conversation_files(harness, from, &query.working_dir, session_id) {
            if copy_unless_held(&path, &into.join(&folder).join(rel))? {
                written += 1;
            }
        }
    }
    drop(guard);
    Ok(written)
}

/// Copy every file under `from` to the same place under `to`
/// ([`copy_unless_held`]); the files written. Nothing when `from` is absent.
fn copy_tree(from: &Path, to: &Path) -> anyhow::Result<usize> {
    let mut written = 0;
    let Ok(entries) = std::fs::read_dir(from) else {
        return Ok(0);
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            written += copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() && copy_unless_held(&entry.path(), &target)? {
            written += 1;
        }
    }
    Ok(written)
}

/// Copy `from` over `to` unless `to` already holds it: as long and written
/// since (no byte read), the same bytes (a Tentative relaunched or resumed
/// writes no entry twice), or more of them (a harness that cut its file does
/// not cut the mirror). Written aside then renamed: a reader never sees half
/// a copy. Whether it wrote.
fn copy_unless_held(from: &Path, to: &Path) -> anyhow::Result<bool> {
    let source = std::fs::metadata(from).with_context(|| format!("read {}", from.display()))?;
    if let Ok(held) = std::fs::metadata(to) {
        if held.len() > source.len() {
            return Ok(false);
        }
        let newer = |m: &std::fs::Metadata| m.modified().ok();
        if held.len() == source.len() && newer(&held) >= newer(&source) {
            return Ok(false);
        }
    }
    let bytes = std::fs::read(from).with_context(|| format!("read {}", from.display()))?;
    if std::fs::read(to).is_ok_and(|held| held == bytes) {
        return Ok(false);
    }
    let parent = to
        .parent()
        .with_context(|| format!("{} has no folder", to.display()))?;
    std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    let mut aside = to.as_os_str().to_owned();
    aside.push(".copying");
    let aside = PathBuf::from(aside);
    std::fs::write(&aside, bytes).with_context(|| format!("write {}", aside.display()))?;
    std::fs::rename(&aside, to)
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&aside);
        })
        .with_context(|| format!("write {}", to.display()))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{copy, copy_tree, copy_unless_held, seal};
    use crate::application::sandboxes::{MirrorRequest, TranscriptLocations};

    #[test]
    fn a_copy_is_written_once_grows_with_its_source_and_never_shrinks() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (
            dir.path().join("live.jsonl"),
            dir.path().join("m/p/s.jsonl"),
        );
        std::fs::write(&from, "a\n").unwrap();
        assert!(copy_unless_held(&from, &to).unwrap(), "a first copy");
        assert!(
            !copy_unless_held(&from, &to).unwrap(),
            "the same bytes stay"
        );
        std::fs::write(&from, "a\nb\n").unwrap();
        assert!(
            copy_unless_held(&from, &to).unwrap(),
            "a resumed session grew"
        );
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "a\nb\n");
        std::fs::write(&from, "a\n").unwrap();
        assert!(!copy_unless_held(&from, &to).unwrap(), "a cut source");
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "a\nb\n");
        // Same length, other bytes, written after the copy.
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::write(&from, "x\ny\n").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&from)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(
            copy_unless_held(&from, &to).unwrap(),
            "same length, other bytes"
        );
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "x\ny\n");
        let names: Vec<_> = std::fs::read_dir(to.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(names, vec!["s.jsonl"], "nothing left aside");
    }

    #[test]
    fn a_tree_is_copied_with_its_subfolders_and_an_absent_one_is_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("project");
        std::fs::create_dir_all(from.join("sid/subagents")).unwrap();
        std::fs::write(from.join("sid.jsonl"), "main\n").unwrap();
        std::fs::write(from.join("sid/subagents/agent-1.jsonl"), "sub\n").unwrap();
        let to = dir.path().join("mirror/project");
        assert_eq!(copy_tree(&from, &to).unwrap(), 2);
        assert_eq!(
            copy_tree(&from, &to).unwrap(),
            0,
            "a second copy writes nothing"
        );
        assert_eq!(
            std::fs::read_to_string(to.join("sid/subagents/agent-1.jsonl")).unwrap(),
            "sub\n"
        );
        assert_eq!(copy_tree(&dir.path().join("none"), &to).unwrap(), 0);
    }

    fn request(repo: &Path, run_id: &str) -> MirrorRequest {
        MirrorRequest {
            run_id: run_id.to_string(),
            sandboxed: false,
            run_dir: repo.join(".pdo/runs").join(run_id),
            repo_root: repo.to_path_buf(),
            claude_roots: Vec::new(),
            sessions: Vec::new(),
        }
    }

    #[test]
    fn the_project_folders_of_the_run_go_and_a_sealed_run_is_written_no_more() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, home) = (dir.path().join("repo"), dir.path().join("home"));
        let projects = home.join(".claude/projects");
        let run_dir = repo.join(".pdo/runs/r-sealed");
        let own = pdo_harness::claude_transcript::encode_working_dir(&run_dir.join("worktree"));
        let other = pdo_harness::claude_transcript::encode_working_dir(
            &repo.join(".pdo/runs/r-other/worktree"),
        );
        for folder in [&own, &other] {
            std::fs::create_dir_all(projects.join(folder)).unwrap();
            std::fs::write(projects.join(folder).join("s.jsonl"), "x\n").unwrap();
        }
        let live = TranscriptLocations::live(
            projects.clone(),
            crate::application::sandboxes::HarnessStores::from_home(&home),
        );
        let request = request(&repo, "r-sealed");
        assert_eq!(copy(&live, &request).unwrap(), 1, "its own folder only");
        let mirror = run_dir.join("transcripts");
        assert!(mirror.join(&own).join("s.jsonl").is_file());
        seal("r-sealed");
        std::fs::remove_dir_all(&mirror).unwrap();
        assert_eq!(copy(&live, &request).unwrap(), 0);
        assert!(!mirror.exists(), "a sealed mirror comes back");
    }
}
