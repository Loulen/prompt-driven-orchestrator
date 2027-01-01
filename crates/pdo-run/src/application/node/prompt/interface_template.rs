//! The Modèle d'interface of an interactive node at its launch (CORE-627, ADR
//! draft « l'interface d'un nœud interactif est une page montée par son
//! agent »): the file copied for this NodeRun, its path named in one preamble
//! line, and the Consigne du modèle under the author's prompt when it holds
//! text. Nothing for a node without a template, a node no longer interactive
//! that kept one, or a `script` node.
//!
//! **Where it lands.** `<artifacts>/_interface-templates/<node>/iter-<n>/<file>`:
//! inside the Run's artifacts, so PDO never commits it; a daemon folder
//! (`_`-prefixed, like `_input/` and `_attachments/`), so a provided Runner
//! receives it with the seed that precedes every launch and never relays it
//! back as an output; one folder per iteration, so a NodeRun keeps the file of
//! its own start while a later one takes the template of its own.

use std::path::{Path, PathBuf};

use anyhow::Context;
use pdo_pipeline::domain::pipeline::{
    template_file_name, template_path_beside, InterfaceTemplate, NodeDef, NodeType,
};

use super::AugmentContext;

/// The Blackboard folder of the delivered templates, a sibling of `_input/`.
const TEMPLATES_DIR: &str = "_interface-templates";

/// The template a launch of `node` delivers: an interactive agent's only.
pub fn delivered_template(node: &NodeDef) -> Option<&InterfaceTemplate> {
    (node.node_type == NodeType::Agent && node.interactive)
        .then_some(node.interface_template.as_ref())
        .flatten()
}

/// Where iteration `iter` of `node_id` finds `template`. The name is reduced
/// to its last segment, so a hand-edited YAML never writes out of the folder.
pub fn template_delivery_path(
    artifacts_dir: &Path,
    node_id: &str,
    iter: i64,
    template: &InterfaceTemplate,
) -> PathBuf {
    let name = template_file_name(&template.file);
    let name = if name == "." || name == ".." {
        "template.html".to_string()
    } else {
        name
    };
    artifacts_dir
        .join(TEMPLATES_DIR)
        .join(node_id)
        .join(format!("iter-{iter}"))
        .join(name)
}

/// The preamble's line naming the delivered template's path.
pub(super) fn push_interface_template(preamble: &mut String, ctx: &AugmentContext<'_>) {
    let Some(template) = delivered_template(ctx.node) else {
        return;
    };
    let path = template_delivery_path(ctx.artifacts_dir, &ctx.node.id, ctx.iter, template);
    preamble.push_str("## Interface template\n\n");
    preamble.push_str(&format!(
        "The pipeline's author attached an interface template to this node, an example \
         HTML page: `{}`.\n\n",
        path.display()
    ));
}

/// The Consigne du modèle the session receives under the author's prompt:
/// the delivered template's, when it holds text.
pub(super) fn usage_prompt(node: &NodeDef) -> Option<&str> {
    delivered_template(node).and_then(InterfaceTemplate::usage_prompt)
}

/// Copy the template the launch of `ctx` delivers from the Run's copy of its
/// pipeline (`pipeline_path`, ADR-0085) to the path its preamble names,
/// byte for byte. `None` when the launch delivers none. Before the session
/// launches: a provided Runner receives it with the seed of that launch.
pub fn deliver_interface_template(
    pipeline_path: &Path,
    ctx: &AugmentContext<'_>,
) -> anyhow::Result<Option<PathBuf>> {
    let Some(template) = delivered_template(ctx.node) else {
        return Ok(None);
    };
    let source = template_path_beside(pipeline_path, &template.sha256)
        .with_context(|| format!("interface template of node '{}': no SHA-256", ctx.node.id))?;
    let dest = template_delivery_path(ctx.artifacts_dir, &ctx.node.id, ctx.iter, template);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    std::fs::copy(&source, &dest).with_context(|| {
        format!(
            "interface template {} of node '{}' not delivered from {}",
            template.file,
            ctx.node.id,
            source.display()
        )
    })?;
    Ok(Some(dest))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use pdo_pipeline::domain::pipeline::{parse_pipeline, template_sha256, PipelineDef};

    use super::super::{build_full_prompt, build_preamble};
    use super::*;

    const PAGE: &[u8] = b"<!doctype html><html><body>Q1 \xc3\xa9</body></html>\n";

    /// A pipeline whose node `grill` is `node_yaml` (indented under `- id`).
    fn pipeline(node_yaml: &str) -> PipelineDef {
        let yaml = format!(
            "name: t\nnodes:\n  - id: start\n    name: Start\n    type: start\n    outputs:\n      - name: user_prompt\n  - id: grill\n    name: Grill\n{node_yaml}  - id: end\n    name: End\n    type: end\n    inputs:\n      - name: result\n"
        );
        parse_pipeline(&yaml).unwrap().pipeline
    }

    fn template_yaml(prompt: Option<&str>) -> String {
        let mut yaml = format!(
            "    interface_template:\n      file: grilling.html\n      sha256: {}\n      size: {}\n",
            template_sha256(PAGE),
            PAGE.len()
        );
        if let Some(prompt) = prompt {
            yaml.push_str(&format!("      prompt: {prompt:?}\n"));
        }
        yaml
    }

    fn ctx<'a>(
        pipeline: &'a PipelineDef,
        artifacts_dir: &'a Path,
        iter: i64,
        vars: &'a HashMap<String, serde_yaml::Value>,
    ) -> AugmentContext<'a> {
        AugmentContext {
            pipeline,
            node: &pipeline.nodes[1],
            run_id: "20260101-120000-abc1234",
            iter,
            artifacts_dir,
            variables: vars,
            daemon_url: "http://localhost:5172",
            foreach_context: None,
            source_worktree_dir: None,
            shared_worktree_dir: None,
            no_repo: false,
            input_images: Vec::new(),
            input_files: Vec::new(),
            start_prompt_present: false,
            source_iters: HashMap::new(),
            absent_sources: Default::default(),
            repeated_iters: HashMap::new(),
            secondary_repos: Vec::new(),
            reused_sub_worktree: false,
            interrupted_git_ops: &[],
            partial_outputs: &[],
            extension_preamble: None,
            public_url: None,
            question_tool_framed: false,
            removals_guarded: false,
            source_branch: None,
        }
    }

    const ARTIFACTS: &str = "/repo/.pdo/artifacts";
    const LINE: &str = "## Interface template\n\nThe pipeline's author attached an interface \
        template to this node, an example HTML page: \
        `/repo/.pdo/artifacts/_interface-templates/grill/iter-1/grilling.html`.\n\n";

    #[test]
    fn an_interactive_node_with_a_template_names_its_path_and_gets_its_usage_prompt() {
        let vars = HashMap::new();
        let p = pipeline(&format!(
            "    type: agent\n    interactive: true\n{}",
            template_yaml(Some("Run this grilling in a page.\n"))
        ));
        let ctx = ctx(&p, Path::new(ARTIFACTS), 1, &vars);
        let preamble = build_preamble(&ctx);
        assert!(preamble.contains(LINE), "{preamble}");
        assert!(
            preamble.find(LINE).unwrap() < preamble.find("## Outputs").unwrap(),
            "the line sits after the inputs, before the outputs"
        );
        assert_eq!(
            build_full_prompt(&ctx, "Grill the plan."),
            format!(
                "{preamble}---\n\nGrill the plan.\n\n---\n\nRun this grilling in a page.\
                 \n\n---\n\n/pdo-interactive\n"
            )
        );
    }

    #[test]
    fn a_blank_usage_prompt_adds_nothing_but_the_file_stays_named() {
        let vars = HashMap::new();
        for prompt in [None, Some("  \n")] {
            let p = pipeline(&format!(
                "    type: agent\n    interactive: true\n{}",
                template_yaml(prompt)
            ));
            let ctx = ctx(&p, Path::new(ARTIFACTS), 1, &vars);
            let preamble = build_preamble(&ctx);
            assert!(preamble.contains(LINE), "{preamble}");
            assert_eq!(
                build_full_prompt(&ctx, "Grill the plan."),
                format!("{preamble}---\n\nGrill the plan.\n\n---\n\n/pdo-interactive\n")
            );
        }
    }

    #[test]
    fn no_template_a_quiet_node_or_a_script_leave_the_prompt_byte_identical() {
        let vars = HashMap::new();
        let template = template_yaml(Some("Run this grilling in a page."));
        let cases = [
            ("    type: agent\n    interactive: true\n", false),
            ("    type: agent\n", true),
        ];
        for (node, with_template) in cases {
            let plain = pipeline(node);
            let kept = if with_template {
                pipeline(&format!("{node}{template}"))
            } else {
                plain.clone()
            };
            let dir = Path::new(ARTIFACTS);
            assert_eq!(
                build_full_prompt(&ctx(&kept, dir, 1, &vars), "Do it."),
                build_full_prompt(&ctx(&plain, dir, 1, &vars), "Do it."),
            );
            assert!(delivered_template(&kept.nodes[1]).is_none());
        }
        // A script cannot carry one (the pipeline refuses it); built by hand,
        // it delivers nothing still.
        let mut script = pipeline("    type: script\n");
        let with = pipeline(&format!(
            "    type: agent\n    interactive: true\n{template}"
        ));
        script.nodes[1].interactive = true;
        script.nodes[1].interface_template = with.nodes[1].interface_template.clone();
        assert!(delivered_template(&script.nodes[1]).is_none());
        assert!(
            !build_preamble(&ctx(&script, Path::new(ARTIFACTS), 1, &vars))
                .contains("## Interface template")
        );
    }

    /// The Run's copy of its pipeline, with the template beside it.
    fn run_copy(dir: &Path, bytes: &[u8]) -> PathBuf {
        let pipeline_path = dir.join("pipeline.yaml");
        let stored = template_path_beside(&pipeline_path, &template_sha256(bytes)).unwrap();
        std::fs::create_dir_all(stored.parent().unwrap()).unwrap();
        std::fs::write(stored, bytes).unwrap();
        pipeline_path
    }

    #[test]
    fn the_launch_copies_the_template_byte_for_byte_where_the_preamble_says() {
        let tmp = tempfile::tempdir().unwrap();
        let vars = HashMap::new();
        let pipeline_path = run_copy(tmp.path(), PAGE);
        let artifacts = tmp.path().join("worktree/.pdo/artifacts");
        let p = pipeline(&format!(
            "    type: agent\n    interactive: true\n{}",
            template_yaml(None)
        ));
        let ctx = ctx(&p, &artifacts, 2, &vars);

        let delivered = deliver_interface_template(&pipeline_path, &ctx)
            .unwrap()
            .unwrap();

        assert_eq!(std::fs::read(&delivered).unwrap(), PAGE);
        assert_eq!(
            delivered,
            artifacts.join("_interface-templates/grill/iter-2/grilling.html")
        );
        assert!(build_preamble(&ctx).contains(&format!("`{}`", delivered.display())));
    }

    #[test]
    fn a_later_iteration_takes_the_new_template_and_the_earlier_keeps_its_own() {
        let tmp = tempfile::tempdir().unwrap();
        let vars = HashMap::new();
        let artifacts = tmp.path().join("worktree/.pdo/artifacts");
        let first = pipeline(&format!(
            "    type: agent\n    interactive: true\n{}",
            template_yaml(None)
        ));
        let pipeline_path = run_copy(tmp.path(), PAGE);
        let one = deliver_interface_template(&pipeline_path, &ctx(&first, &artifacts, 1, &vars))
            .unwrap()
            .unwrap();

        let v2: &[u8] = b"<html>v2</html>";
        run_copy(tmp.path(), v2);
        let mut second = first.clone();
        let template = second.nodes[1].interface_template.as_mut().unwrap();
        template.sha256 = template_sha256(v2);
        let two = deliver_interface_template(&pipeline_path, &ctx(&second, &artifacts, 2, &vars))
            .unwrap()
            .unwrap();

        assert_eq!(std::fs::read(one).unwrap(), PAGE);
        assert_eq!(std::fs::read(two).unwrap(), v2);
    }

    #[test]
    fn nothing_is_delivered_without_a_template_and_a_missing_one_is_named() {
        let tmp = tempfile::tempdir().unwrap();
        let vars = HashMap::new();
        let artifacts = tmp.path().join("a");
        let plain = pipeline("    type: agent\n    interactive: true\n");
        let pipeline_path = tmp.path().join("pipeline.yaml");
        assert_eq!(
            deliver_interface_template(&pipeline_path, &ctx(&plain, &artifacts, 1, &vars)).unwrap(),
            None
        );
        assert!(!artifacts.join("_interface-templates").exists());

        let named = pipeline(&format!(
            "    type: agent\n    interactive: true\n{}",
            template_yaml(None)
        ));
        let error = deliver_interface_template(&pipeline_path, &ctx(&named, &artifacts, 1, &vars))
            .unwrap_err();
        assert!(
            format!("{error:#}").contains("interface template grilling.html of node 'grill'"),
            "{error:#}"
        );
    }

    #[test]
    fn a_forged_file_name_never_leaves_the_folder() {
        let mut template = pipeline(&format!(
            "    type: agent\n    interactive: true\n{}",
            template_yaml(None)
        ))
        .nodes[1]
            .interface_template
            .clone()
            .unwrap();
        let dir = Path::new(ARTIFACTS);
        let folder = dir.join("_interface-templates/grill/iter-1");
        template.file = "../../../etc/evil.html".into();
        assert_eq!(
            template_delivery_path(dir, "grill", 1, &template),
            folder.join("evil.html")
        );
        template.file = "..".into();
        assert_eq!(
            template_delivery_path(dir, "grill", 1, &template),
            folder.join("template.html")
        );
    }
}
