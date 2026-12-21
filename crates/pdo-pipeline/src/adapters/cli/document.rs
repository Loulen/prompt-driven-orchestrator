//! `pdo pipeline export`: the portable document (ADR-0059) and its skills zip.

use anyhow::{Context, Result};
use pdo_platform::adapters::cli::daemon::{segment, Daemon};

/// The portable document to `output` (the standard output when absent), and
/// its skills zip to `skills` when the pipeline references a skill.
pub(super) fn export(
    daemon: &Daemon,
    id: &str,
    output: Option<String>,
    skills: Option<String>,
) -> Result<()> {
    let document = daemon
        .get(&format!("/pipelines/{}/document", segment(id)))?
        .ok()?
        .text();
    if let Some(zip) = skills {
        let bytes = daemon.get_bytes(&format!("/pipelines/{}/document/skills", segment(id)))?;
        if bytes.is_empty() {
            eprintln!("{id} references no skill: no zip written");
        } else {
            std::fs::write(&zip, bytes).with_context(|| format!("cannot write {zip}"))?;
            eprintln!("skills written to {zip}");
        }
    }
    match output {
        Some(path) => {
            std::fs::write(&path, document).with_context(|| format!("cannot write {path}"))?;
            eprintln!("{id} exported to {path}");
        }
        None => print!("{document}"),
    }
    Ok(())
}
