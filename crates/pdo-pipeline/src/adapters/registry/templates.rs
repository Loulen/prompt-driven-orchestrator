//! The Modèles d'interface of a pipeline on disk:
//! `<id>.prompts/templates/<sha256>.html`, beside its prompts, so a rename
//! moves them and a delete removes them with the prompts.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::domain::pipeline::{is_template_sha256, TEMPLATES_DIR};

/// The templates folder of the sidecar directory `prompts_dir`.
pub(super) fn templates_dir(prompts_dir: &Path) -> PathBuf {
    prompts_dir.join(TEMPLATES_DIR)
}

/// Where the template `sha256` of the pipeline file at `path` sits; `None`
/// for a name that is no SHA-256 (never a path out of the folder).
pub(super) fn template_path(path: &Path, sha256: &str) -> Option<PathBuf> {
    is_template_sha256(sha256)
        .then(|| templates_dir(&path.with_extension("prompts")).join(format!("{sha256}.html")))
}

/// The template `sha256` of the pipeline file at `path`.
pub(super) fn read_template(path: &Path, sha256: &str) -> Option<String> {
    std::fs::read_to_string(template_path(path, sha256)?).ok()
}

/// Write each template of `templates` into the sidecar directory
/// `prompts_dir` (staged by the caller).
pub(super) fn write_templates(
    prompts_dir: &Path,
    templates: &BTreeMap<String, String>,
) -> Result<(), String> {
    if templates.is_empty() {
        return Ok(());
    }
    let dir = templates_dir(prompts_dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("stage templates: {e}"))?;
    for (sha256, html) in templates {
        if !is_template_sha256(sha256) {
            return Err(format!("template {sha256}: not a SHA-256"));
        }
        std::fs::write(dir.join(format!("{sha256}.html")), html)
            .map_err(|e| format!("write template {sha256}: {e}"))?;
    }
    Ok(())
}

/// Every template of the sidecar directory `prompts_dir`, by SHA-256: what a
/// Run's copy of the pipeline (`<run>/pipeline.prompts/`) carries.
pub fn read_templates_dir(prompts_dir: &Path) -> BTreeMap<String, String> {
    let Ok(entries) = std::fs::read_dir(templates_dir(prompts_dir)) else {
        return BTreeMap::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let sha256 = path
                .file_name()?
                .to_str()?
                .strip_suffix(".html")?
                .to_string();
            is_template_sha256(&sha256)
                .then(|| Some((sha256, std::fs::read_to_string(&path).ok()?)))
                .flatten()
        })
        .collect()
}
