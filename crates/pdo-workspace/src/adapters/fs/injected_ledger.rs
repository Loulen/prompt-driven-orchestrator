//! The ledger of the artifacts the daemon wrote into a Run on its own (an
//! injection, a local skip's outputs) since the last seed of its Runner: one
//! entry per line (`<order> <path>`, the path relative to the Run's
//! `.pdo/artifacts`), in
//! `<run worktree>/.pdo/injected-artifacts`. A provided Runner only fills what
//! it is missing at a seed; these paths overwrite its copy, once (CORE-503,
//! ADR-0114 §15).

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

/// Inject (an async handler) and seed (a launch thread) share the ledger in
/// one daemon process.
static LEDGER: Mutex<()> = Mutex::new(());

/// The ledger of the Run whose worktree is `run_worktree`: under `.pdo/`,
/// outside `.pdo/artifacts`, so no seed ships it and no artifact list shows it.
pub fn path(run_worktree: &Path) -> PathBuf {
    run_worktree.join(".pdo").join("injected-artifacts")
}

/// `rel` as the ledger writes it: its plain components joined by `/`.
/// `None` for an empty path or one with `..`, a root or a prefix.
pub fn normalize(rel: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for c in rel.components() {
        match c {
            Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// The artifacts pending at a seed, each with the order of its last record:
/// a path recorded again after this read keeps its new entry at the forget.
pub type Pending = BTreeMap<String, u64>;

/// Record that the daemon wrote the artifact `rel` (relative to the Run's
/// `.pdo/artifacts`): the next seed overwrites the Runner's copy. Recorded
/// again, it takes a new order, so a seed in flight does not forget it.
pub fn record(run_worktree: &Path, rel: &Path) -> anyhow::Result<()> {
    let Some(rel) = normalize(rel) else {
        anyhow::bail!("not a relative artifact path: {}", rel.display());
    };
    let _held = LEDGER.lock().unwrap_or_else(|e| e.into_inner());
    let mut ledger = read(run_worktree);
    let next = ledger.values().max().map_or(1, |m| m + 1);
    ledger.insert(rel, next);
    write(run_worktree, &ledger)
}

/// The artifacts written by the daemon since the last seed. A missing or
/// unreadable ledger is an empty one.
pub fn pending(run_worktree: &Path) -> Pending {
    let _held = LEDGER.lock().unwrap_or_else(|e| e.into_inner());
    read(run_worktree)
}

/// Drop the `shipped` entries, keeping what was recorded since they were
/// read (a new path, or a shipped one recorded again).
pub fn forget(run_worktree: &Path, shipped: &Pending) -> anyhow::Result<()> {
    if shipped.is_empty() {
        return Ok(());
    }
    let _held = LEDGER.lock().unwrap_or_else(|e| e.into_inner());
    let mut ledger = read(run_worktree);
    ledger.retain(|rel, order| shipped.get(rel) != Some(order));
    write(run_worktree, &ledger)
}

/// One entry per line: `<order> <path>`.
fn read(run_worktree: &Path) -> Pending {
    std::fs::read_to_string(path(run_worktree))
        .map(|text| {
            text.lines()
                .filter_map(|l| {
                    let (order, rel) = l.trim().split_once(' ')?;
                    Some((rel.to_string(), order.parse().ok()?))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The whole ledger, written aside then renamed; removed when empty.
fn write(run_worktree: &Path, ledger: &Pending) -> anyhow::Result<()> {
    use anyhow::Context;
    let dest = path(run_worktree);
    if ledger.is_empty() {
        return match std::fs::remove_file(&dest) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(e).with_context(|| format!("remove {}", dest.display()))
            }
            _ => Ok(()),
        };
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let mut text = String::new();
    for (rel, order) in ledger {
        text.push_str(&format!("{order} {rel}\n"));
    }
    let aside = dest.with_file_name(format!(".injected-artifacts.{}.part", std::process::id()));
    std::fs::write(&aside, text).with_context(|| format!("write {}", aside.display()))?;
    std::fs::rename(&aside, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&aside);
        anyhow::anyhow!("write {}: {e}", dest.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(run_worktree: &Path) -> Vec<String> {
        pending(run_worktree).into_keys().collect()
    }

    fn only(ledger: &Pending, rel: &str) -> Pending {
        ledger
            .iter()
            .filter(|(r, _)| *r == rel)
            .map(|(r, o)| (r.clone(), *o))
            .collect()
    }

    #[test]
    fn a_path_recorded_twice_is_pending_once_and_forgetting_one_keeps_the_other() {
        let wt = tempfile::tempdir().unwrap();
        assert!(pending(wt.path()).is_empty(), "no ledger: nothing pending");
        record(wt.path(), Path::new("A/iter-1/out/output.md")).unwrap();
        record(wt.path(), Path::new("./A/iter-1/out/output.md")).unwrap();
        record(wt.path(), Path::new("B/iter-1/out/output.md")).unwrap();
        assert_eq!(
            paths(wt.path()),
            ["A/iter-1/out/output.md", "B/iter-1/out/output.md"]
        );
        let ledger = pending(wt.path());
        forget(wt.path(), &only(&ledger, "A/iter-1/out/output.md")).unwrap();
        assert_eq!(paths(wt.path()), ["B/iter-1/out/output.md"]);
        forget(wt.path(), &ledger).unwrap();
        assert!(pending(wt.path()).is_empty());
        assert!(!path(wt.path()).exists(), "an empty ledger is removed");
    }

    #[test]
    fn a_path_recorded_after_the_pending_set_was_read_survives_its_forget() {
        let wt = tempfile::tempdir().unwrap();
        record(wt.path(), Path::new("A/iter-1/out/output.md")).unwrap();
        let shipped = pending(wt.path());
        record(wt.path(), Path::new("A/iter-1/notes/output.md")).unwrap();
        forget(wt.path(), &shipped).unwrap();
        assert_eq!(paths(wt.path()), ["A/iter-1/notes/output.md"]);
    }

    #[test]
    fn a_path_recorded_again_while_a_seed_ships_it_stays_pending() {
        let wt = tempfile::tempdir().unwrap();
        record(wt.path(), Path::new("A/iter-1/out/output.md")).unwrap();
        let shipped = pending(wt.path());
        record(wt.path(), Path::new("A/iter-1/out/output.md")).unwrap();
        forget(wt.path(), &shipped).unwrap();
        assert_eq!(paths(wt.path()), ["A/iter-1/out/output.md"]);
    }

    #[test]
    fn a_path_escaping_the_artifacts_is_refused() {
        let wt = tempfile::tempdir().unwrap();
        assert!(record(wt.path(), Path::new("../x.md")).is_err());
        assert!(record(wt.path(), Path::new("/abs.md")).is_err());
        assert!(record(wt.path(), Path::new("")).is_err());
        assert!(pending(wt.path()).is_empty());
    }
}
