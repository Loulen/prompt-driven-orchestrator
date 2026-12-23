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
