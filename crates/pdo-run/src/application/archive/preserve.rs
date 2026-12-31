//! What the teardown of a Run keeps in its durable store (ADR-0020): its
//! artifacts, its pipeline and its prompts, copied BEFORE its worktree goes.

use tracing::warn;

/// Recursively copy `src` into `dst`. Plain files and subdirectories ONLY — sound
/// because the artifacts tree the callers copy holds `output.md` files plus optional
/// images, with no symlinks or nested `.git`.
pub(crate) fn copy_dir_all(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_all(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
            keep_mtime(&from, &to);
        }
    }
    Ok(())
}

/// Give the copy at `to` the mtime of `from`: an output's mtime is when it was
/// written, and the node panel shows it, archived or not. `std::fs::copy`
/// stamps the copy with the archive instant instead. Best effort: on failure
/// the copy stays, with the copy's own date.
fn keep_mtime(from: &std::path::Path, to: &std::path::Path) {
    let Ok(mtime) = std::fs::metadata(from).and_then(|m| m.modified()) else {
        return;
    };
    // `std::fs::copy` carries a read-only source's permissions over: then a
    // read-only handle, enough on Unix where the owner sets the times.
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(to)
        .or_else(|_| std::fs::File::open(to));
    if let Ok(file) = file {
        let _ = file.set_modified(mtime);
    }
}

/// Copy `src` over `dst` whole: written beside `dst` first, then moved in
/// place, so that a reader of an archived Run's outputs reads its durable
/// copy complete, or its live one while the copy is not there yet.
fn copy_dir_whole(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    let staging = staging_of(dst);
    if staging.exists() {
        std::fs::remove_dir_all(&staging)?;
    }
    copy_dir_all(src, &staging)?;
    if dst.is_dir() {
        std::fs::remove_dir_all(dst)?;
    }
    std::fs::rename(&staging, dst)
}

/// Where a copy to `dst` is written before it is moved in place.
fn staging_of(dst: &std::path::Path) -> std::path::PathBuf {
    let mut name = dst.file_name().unwrap_or_default().to_os_string();
    name.push(".partial");
    dst.with_file_name(name)
}

/// [`copy_dir_whole`] for one file. Its mtime is kept: that of a Run's pipeline
/// says since when its edges are what they are (`domain::branches`).
fn copy_file_whole(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    let staging = staging_of(dst);
    std::fs::copy(src, &staging)?;
    keep_mtime(src, &staging);
    std::fs::rename(&staging, dst)
}

/// Preserve a run's durable outputs from the soon-to-be-destroyed repo-local
/// `run_dir` into its durable store `durable` (`<home>/.pdo/runs/<id>/`, the
/// daemon's home), so an archived run stays inspectable
/// (ADR-0020).
///
/// Best-effort throughout: any failure is logged and swallowed, because archival MUST
/// still succeed and append `RunArchived`. Called from the teardown **before** the
/// worktree is destroyed — copy first, delete after.
pub(crate) fn preserve_run_outputs_on_archive(
    run_dir: &std::path::Path,
    shared_tree: &std::path::Path,
    run_id: &str,
    durable: Option<&std::path::Path>,
) {
    let Some(durable) = durable else {
        warn!("#315: no home root — skipping durable output preservation for run {run_id}");
        return;
    };

    // If the run dir IS the durable store (a repo that is $HOME, or a Run sans
    // dépôt without a Racine des Runs, CORE-383), the pipeline already sits
    // where the store keeps it; only the artifacts move up from the tree.
    let same = match (run_dir.canonicalize(), durable.canonicalize()) {
        (Ok(run_dir), Ok(durable)) => run_dir == durable,
        _ => run_dir == durable,
    };

    let src_artifacts = shared_tree.join(".pdo").join("artifacts");
    if same {
        if src_artifacts.is_dir() {
            if let Err(e) = copy_dir_whole(&src_artifacts, &durable.join("artifacts")) {
                warn!("#315: failed to preserve artifacts for run {run_id}: {e}");
            }
        }
        return;
    }
    let src_yaml = run_dir.join("pipeline.yaml");
    let src_prompts = run_dir.join("pipeline.prompts");

    // Nothing on disk to preserve. Return WITHOUT creating an empty durable dir, or a
    // no-op archive litters `~/.pdo/runs/` with hollow directories.
    if !src_artifacts.is_dir() && !src_yaml.is_file() && !src_prompts.is_dir() {
        return;
    }

    if let Err(e) = std::fs::create_dir_all(durable) {
        warn!(
            "#315: failed to create durable dir {}: {e}",
            durable.display()
        );
        return;
    }

    if src_artifacts.is_dir() {
        if let Err(e) = copy_dir_whole(&src_artifacts, &durable.join("artifacts")) {
            warn!("#315: failed to preserve artifacts for run {run_id}: {e}");
        }
    }

    if src_yaml.is_file() {
        if let Err(e) = copy_file_whole(&src_yaml, &durable.join("pipeline.yaml")) {
            warn!("#315: failed to preserve pipeline.yaml for run {run_id}: {e}");
        }
    }

    if src_prompts.is_dir() {
        if let Err(e) = copy_dir_whole(&src_prompts, &durable.join("pipeline.prompts")) {
            warn!("#315: failed to preserve pipeline.prompts for run {run_id}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn age(path: &std::path::Path, by: Duration) -> SystemTime {
        let t = SystemTime::now() - by;
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(t)
            .unwrap();
        t
    }

    fn mtime(path: &std::path::Path) -> SystemTime {
        std::fs::metadata(path).unwrap().modified().unwrap()
    }

    /// CORE-282: archiving keeps when each file was written, nested ones too,
    /// so an archived output shows the same date as before.
    #[test]
    fn copy_dir_all_keeps_the_mtimes() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir_all(src.join("node/iter-1/out")).unwrap();
        let top = src.join("top.md");
        let nested = src.join("node/iter-1/out/output.md");
        std::fs::write(&top, "a").unwrap();
        std::fs::write(&nested, "b").unwrap();
        let top_t = age(&top, Duration::from_secs(3 * 3600));
        let nested_t = age(&nested, Duration::from_secs(600));

        let dst = tmp.path().join("dst");
        copy_dir_all(&src, &dst).unwrap();

        assert_eq!(mtime(&dst.join("top.md")), top_t);
        assert_eq!(mtime(&dst.join("node/iter-1/out/output.md")), nested_t);
    }

    /// The date of a Run's pipeline tells the laps played before its last edit.
    #[test]
    fn copy_file_whole_keeps_the_mtime() {
        let tmp = tempfile::tempdir().unwrap();
        let (src, dst) = (tmp.path().join("a.yaml"), tmp.path().join("b.yaml"));
        std::fs::write(&src, "a").unwrap();
        let written = age(&src, Duration::from_secs(3600));
        copy_file_whole(&src, &dst).unwrap();
        assert_eq!(mtime(&dst), written);
    }

    /// CORE-282: a read-only file keeps its mtime too (`std::fs::copy` carries
    /// its permissions over to the copy).
    #[cfg(unix)]
    #[test]
    fn copy_dir_all_keeps_the_mtime_of_a_read_only_file() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        let file = src.join("ro.md");
        std::fs::write(&file, "a").unwrap();
        let t = age(&file, Duration::from_secs(3600));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();

        let dst = tmp.path().join("dst");
        copy_dir_all(&src, &dst).unwrap();

        assert_eq!(mtime(&dst.join("ro.md")), t);
    }

    /// CORE-282: a file older than its execution's start stays inherited once
    /// archived; the copy's own date used to make it look freshly written.
    #[test]
    fn an_inherited_file_stays_inherited_after_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("output.md"), "old").unwrap();
        age(&src.join("output.md"), Duration::from_secs(3600));
        let started = chrono::Utc::now() - chrono::Duration::minutes(10);

        let dst = tmp.path().join("dst");
        copy_dir_all(&src, &dst).unwrap();

        assert!(crate::application::node::io::predates(
            &dst.join("output.md"),
            started
        ));
    }
}
