//! What the teardown of a Run keeps in its durable store (ADR-0020): its
//! artifacts, its pipeline and its prompts, copied BEFORE its worktree goes.

use tracing::warn;

use crate::application::paths::durable_run_dir;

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
        }
    }
    Ok(())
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

/// [`copy_dir_whole`] for one file.
fn copy_file_whole(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    let staging = staging_of(dst);
    std::fs::copy(src, &staging)?;
    std::fs::rename(&staging, dst)
}

/// Preserve a run's durable outputs from the soon-to-be-destroyed repo-local
/// `run_dir` into `~/.pdo/runs/<id>/`, so an archived run stays inspectable
/// (ADR-0020).
///
/// Best-effort throughout: any failure is logged and swallowed, because archival MUST
/// still succeed and append `RunArchived`. Called from the teardown **before** the
/// worktree is destroyed — copy first, delete after.
pub(crate) fn preserve_run_outputs_on_archive(
    run_dir: &std::path::Path,
    shared_tree: &std::path::Path,
    run_id: &str,
) {
    let Some(durable) = durable_run_dir(run_id) else {
        warn!("#315: $HOME unset — skipping durable output preservation for run {run_id}");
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

    if let Err(e) = std::fs::create_dir_all(&durable) {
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
