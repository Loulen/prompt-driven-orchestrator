//! The Run's own copy of its pipeline (ADR-0085): the YAML, the prompts of its
//! nodes and the Modèles d'interface they name, beside the Run. Every later
//! reader of the Run (a spawn, the Run's canvas, its export) reads this copy,
//! never the shared pipeline.

use std::path::Path;

use anyhow::{Context, Result};
use pdo_pipeline::domain::pipeline::{referenced_templates, template_path_beside, PipelineDef};

use crate::application::paths::{run_scoped_pipeline_path, run_scoped_prompts_dir};
use crate::application::run_pipeline::launch_source_path;

/// Copy the pipeline file `pipeline_path` (read as `pipeline`) into `run_dir`:
/// `pipeline.yaml`, its prompts in `pipeline.prompts/`, and in
/// `pipeline.prompts/templates/` the templates its nodes name (only those: the
/// registry keeps every template ever uploaded).
pub(crate) fn copy_pipeline_to_run(
    run_dir: &Path,
    pipeline_path: &Path,
    pipeline: &PipelineDef,
) -> Result<()> {
    let dest_yaml = run_scoped_pipeline_path(run_dir);
    if let Some(parent) = dest_yaml.parent() {
        std::fs::create_dir_all(parent).context("create run dir")?;
    }
    std::fs::copy(pipeline_path, &dest_yaml).context("copy pipeline yaml")?;

    let stem = pipeline_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("pipeline");
    let src_prompts = pipeline_path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join(format!("{stem}.prompts"));
    // Always create the prompts dir, even when the template has none, so the file
    // watcher can attach at run creation: it watches non-recursively and there is no
    // later hook to pick the dir up.
    let dest_prompts = run_scoped_prompts_dir(run_dir);
    std::fs::create_dir_all(&dest_prompts).context("create prompts dir")?;
    if src_prompts.is_dir() {
        for entry in std::fs::read_dir(&src_prompts)
            .into_iter()
            .flatten()
            .flatten()
        {
            let p = entry.path();
            if p.is_file() {
                if let Some(name) = p.file_name() {
                    std::fs::copy(&p, dest_prompts.join(name))?;
                }
            }
        }
    }
    copy_templates(pipeline_path, &dest_yaml, pipeline)
}

/// Take back what [`copy_pipeline_to_run`] and `record_launch_source` wrote in
/// `run_dir`, the folder of a Run refused after them.
pub(super) fn remove_pipeline_copy(run_dir: &Path) {
    let _ = std::fs::remove_file(run_scoped_pipeline_path(run_dir));
    let _ = std::fs::remove_dir_all(run_scoped_prompts_dir(run_dir));
    let _ = std::fs::remove_file(launch_source_path(run_dir));
}

/// The templates `pipeline` names, from beside `from` to beside `to`. One
/// that is missing is logged here, and the launch of its node fails saying so
/// (`deliver_interface_template`), rather than name a file that is not there.
fn copy_templates(from: &Path, to: &Path, pipeline: &PipelineDef) -> Result<()> {
    for sha256 in referenced_templates(pipeline) {
        let (Some(src), Some(dest)) = (
            template_path_beside(from, &sha256),
            template_path_beside(to, &sha256),
        ) else {
            continue;
        };
        if !src.is_file() {
            tracing::warn!(
                "interface template {sha256} named by the pipeline is missing from {}",
                src.display()
            );
            continue;
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).context("create templates dir")?;
        }
        std::fs::copy(&src, &dest).with_context(|| format!("copy template {sha256}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pipeline_naming(sha256: &str) -> PipelineDef {
        let yaml = format!(
            "name: t\nnodes:\n  - id: start\n    name: Start\n    type: start\n    outputs:\n      - name: user_prompt\n  - id: grill\n    name: Grill\n    type: agent\n    interactive: true\n    interface_template:\n      file: g.html\n      sha256: {sha256}\n      size: 3\n  - id: end\n    name: End\n    type: end\n    inputs:\n      - name: result\n"
        );
        pdo_pipeline::domain::pipeline::parse_pipeline(&yaml)
            .unwrap()
            .pipeline
    }

    #[test]
    fn the_run_copy_carries_the_templates_its_nodes_name_and_those_only() {
        let tmp = tempfile::tempdir().unwrap();
        let registry = tmp.path().join("registry");
        let named = pdo_pipeline::domain::pipeline::template_sha256(b"<html>named");
        let other = pdo_pipeline::domain::pipeline::template_sha256(b"<html>other");
        let templates = registry.join("p.prompts/templates");
        std::fs::create_dir_all(&templates).unwrap();
        std::fs::write(registry.join("p.yaml"), "name: t\n").unwrap();
        std::fs::write(registry.join("p.prompts/grill.md"), "Grill.").unwrap();
        std::fs::write(templates.join(format!("{named}.html")), "<html>named").unwrap();
        std::fs::write(templates.join(format!("{other}.html")), "<html>other").unwrap();
        let run_dir = tmp.path().join("run");

        copy_pipeline_to_run(&run_dir, &registry.join("p.yaml"), &pipeline_naming(&named)).unwrap();

        let copied = run_dir.join("pipeline.prompts/templates");
        assert_eq!(
            std::fs::read(copied.join(format!("{named}.html"))).unwrap(),
            b"<html>named"
        );
        assert!(!copied.join(format!("{other}.html")).exists());
        assert_eq!(
            std::fs::read_to_string(run_dir.join("pipeline.prompts/grill.md")).unwrap(),
            "Grill."
        );
    }

    #[test]
    fn a_missing_template_does_not_refuse_the_run() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("p.yaml"), "name: t\n").unwrap();
        let run_dir = tmp.path().join("run");
        let sha = "a".repeat(64);
        copy_pipeline_to_run(&run_dir, &tmp.path().join("p.yaml"), &pipeline_naming(&sha)).unwrap();
        assert!(run_dir.join("pipeline.yaml").is_file());
    }
}
