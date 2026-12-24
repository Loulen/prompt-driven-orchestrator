//! The Modèle d'interface of an interactive node and its Consigne du modèle
//! (CONTEXT.md, ADR draft « l'interface d'un nœud interactif est une page
//! montée par son agent »).
//!
//! **Where it is kept.** The node's YAML names the file by its content: the
//! `interface_template` key holds the name the author uploaded, the SHA-256 of
//! the bytes, their size and the Consigne du modèle:
//!
//! ```yaml
//! - id: grill
//!   type: agent
//!   interactive: true
//!   interface_template:
//!     file: grilling.html
//!     sha256: 3f1c…            # 64 lowercase hex digits
//!     size: 34512
//!     prompt: Run this grilling in a page as well as in the conversation.
//! ```
//!
//! The bytes sit beside the prompts, in the pipeline's sidecar directory:
//! `<id>.prompts/templates/<sha256>.html`. A file never changes once written
//! (its name is its content), so every version of the pipeline, a restore and
//! the shared draft read the template they named; a rename moves it with the
//! prompts, a duplicate and an import write it under the new pipeline, and
//! the portable document carries it under `templates:`, by SHA-256.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;

use super::definition::PipelineDef;
use super::node::NodeType;

/// The largest template accepted, in bytes (1 MiB).
pub const MAX_TEMPLATE_BYTES: usize = 1024 * 1024;

/// The folder of the sidecar directory that holds the templates' bytes.
pub const TEMPLATES_DIR: &str = "templates";

/// A node's Modèle d'interface, as its YAML names it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, optional_fields = nullable)]
pub struct InterfaceTemplate {
    /// The name the author uploaded it under: shown, and given back on download.
    pub file: String,
    /// The SHA-256 of its bytes, in lowercase hex: the name of the stored file.
    pub sha256: String,
    /// Its size in bytes.
    #[ts(type = "number")]
    pub size: u64,
    /// The Consigne du modèle: added under the node's prompt at launch when it
    /// holds text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
}

impl InterfaceTemplate {
    /// The Consigne du modèle when it holds text; `None` when blank.
    pub fn usage_prompt(&self) -> Option<&str> {
        self.prompt.as_deref().filter(|p| !p.trim().is_empty())
    }
}

/// An upload the rules accepted: its name, content address and text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedTemplate {
    pub file: String,
    pub sha256: String,
    pub size: u64,
    pub html: String,
}

impl AcceptedTemplate {
    /// The node field naming it, with `prompt` as its Consigne du modèle.
    pub fn named(&self, prompt: Option<String>) -> InterfaceTemplate {
        InterfaceTemplate {
            file: self.file.clone(),
            sha256: self.sha256.clone(),
            size: self.size,
            prompt,
        }
    }
}

/// Why an upload is not taken. Nothing is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateRefusal {
    /// Not an `.html` file, not UTF-8 text, or no HTML document in it.
    NotHtml { file: String },
    /// Larger than [`MAX_TEMPLATE_BYTES`].
    TooLarge { file: String, size: usize },
}

impl TemplateRefusal {
    /// The code a client branches on.
    pub fn code(&self) -> &'static str {
        match self {
            TemplateRefusal::NotHtml { .. } => "template_not_html",
            TemplateRefusal::TooLarge { .. } => "template_too_large",
        }
    }

    /// The sentence a person reads.
    pub fn message(&self) -> String {
        match self {
            TemplateRefusal::NotHtml { file } => format!("{file} is not an HTML file."),
            TemplateRefusal::TooLarge { file, size } => format!(
                "{file} weighs {} KB, more than the 1 MB a template may weigh.",
                size.div_ceil(1024)
            ),
        }
    }
}

/// The name a template is kept under: the last segment of what the client
/// sent, `template.html` when nothing is left.
pub fn template_file_name(raw: &str) -> String {
    let name = raw.rsplit(['/', '\\']).next().unwrap_or("").trim();
    if name.is_empty() {
        "template.html".to_string()
    } else {
        name.chars().take(255).collect()
    }
}

/// The rules of an upload: an `.html` (or `.htm`) file, UTF-8, holding an
/// HTML document, of at most [`MAX_TEMPLATE_BYTES`].
pub fn accept_template(raw_name: &str, bytes: &[u8]) -> Result<AcceptedTemplate, TemplateRefusal> {
    let file = template_file_name(raw_name);
    let lower = file.to_ascii_lowercase();
    if !(lower.ends_with(".html") || lower.ends_with(".htm")) {
        return Err(TemplateRefusal::NotHtml { file });
    }
    if bytes.len() > MAX_TEMPLATE_BYTES {
        return Err(TemplateRefusal::TooLarge {
            file,
            size: bytes.len(),
        });
    }
    let Ok(html) = std::str::from_utf8(bytes) else {
        return Err(TemplateRefusal::NotHtml { file });
    };
    let head = html.to_ascii_lowercase();
    if !(head.contains("<!doctype html") || head.contains("<html")) {
        return Err(TemplateRefusal::NotHtml { file });
    }
    Ok(AcceptedTemplate {
        file,
        sha256: template_sha256(bytes),
        size: bytes.len() as u64,
        html: html.to_string(),
    })
}

/// The SHA-256 of `bytes`, in lowercase hex.
pub fn template_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether `value` is a SHA-256 in lowercase hex: the only names the store
/// reads or writes, so no path ever leaves the templates folder.
pub fn is_template_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Where the template `sha256` of the pipeline file `pipeline_path` sits:
/// `<stem>.prompts/templates/<sha256>.html`, beside its prompts, for the
/// registry's file as for a Run's copy. `None` for a name that is no SHA-256
/// (never a path out of the folder).
pub fn template_path_beside(pipeline_path: &Path, sha256: &str) -> Option<PathBuf> {
    is_template_sha256(sha256).then(|| {
        pipeline_path
            .with_extension("prompts")
            .join(TEMPLATES_DIR)
            .join(format!("{sha256}.html"))
    })
}

/// The templates the nodes of `pipeline` name, by SHA-256.
pub fn referenced_templates(pipeline: &PipelineDef) -> BTreeSet<String> {
    pipeline
        .nodes
        .iter()
        .filter_map(|node| node.interface_template.as_ref())
        .map(|template| template.sha256.clone())
        .collect()
}

/// Why `pipeline` cannot carry its templates: one on a node that runs no
/// agent, or one whose name is no SHA-256. `None` when they all hold.
pub fn template_refusal(pipeline: &PipelineDef) -> Option<String> {
    pipeline.nodes.iter().find_map(|node| {
        let template = node.interface_template.as_ref()?;
        if node.node_type != NodeType::Agent {
            return Some(format!(
                "node '{}': an interface template belongs to an agent node only",
                node.id
            ));
        }
        (!is_template_sha256(&template.sha256)).then(|| {
            format!(
                "node '{}': interface_template.sha256 must be 64 lowercase hex digits",
                node.id
            )
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "<!doctype html><html><body>Q1</body></html>";

    #[test]
    fn an_html_file_is_taken_under_its_content_address() {
        let accepted = accept_template("dir/grilling.html", PAGE.as_bytes()).unwrap();
        assert_eq!(accepted.file, "grilling.html");
        assert_eq!(accepted.size, PAGE.len() as u64);
        assert!(is_template_sha256(&accepted.sha256));
        assert_eq!(accepted.sha256, template_sha256(PAGE.as_bytes()));
        assert_eq!(accepted.html, PAGE);
    }

    #[test]
    fn another_type_or_a_heavier_file_is_refused_with_its_reason() {
        let not_html = accept_template("notes.md", b"# notes").unwrap_err();
        assert_eq!(not_html.code(), "template_not_html");
        assert_eq!(not_html.message(), "notes.md is not an HTML file.");
        let no_document = accept_template("x.html", b"plain text").unwrap_err();
        assert_eq!(no_document.code(), "template_not_html");
        let binary = accept_template("x.html", &[0xff, 0xfe, 0x00]).unwrap_err();
        assert_eq!(binary.code(), "template_not_html");
        let big = format!("<html>{}</html>", "x".repeat(MAX_TEMPLATE_BYTES));
        let too_large = accept_template("big.html", big.as_bytes()).unwrap_err();
        assert_eq!(too_large.code(), "template_too_large");
        assert!(too_large.message().starts_with("big.html weighs 1025 KB"));
        let exactly = format!("<html>{}", "x".repeat(MAX_TEMPLATE_BYTES - 6));
        assert!(accept_template("max.HTM", exactly.as_bytes()).is_ok());
    }

    #[test]
    fn the_usage_prompt_counts_only_when_it_holds_text() {
        let accepted = accept_template("t.html", PAGE.as_bytes()).unwrap();
        assert_eq!(accepted.named(None).usage_prompt(), None);
        assert_eq!(accepted.named(Some("  \n".into())).usage_prompt(), None);
        assert_eq!(
            accepted
                .named(Some("Fill the data block.".into()))
                .usage_prompt(),
            Some("Fill the data block.")
        );
    }

    fn pipeline_with(node: &str) -> String {
        format!(
            "name: t\nnodes:\n  - id: start\n    name: Start\n    type: start\n    outputs:\n      - name: user_prompt\n{node}  - id: end\n    name: End\n    type: end\n    inputs:\n      - name: result\n"
        )
    }

    #[test]
    fn a_template_parses_on_an_agent_node_only_and_named_by_its_content() {
        let sha = "d".repeat(64);
        let field = format!("    interface_template:\n      file: g.html\n      sha256: {sha}\n      size: 3\n      prompt: Fill it.\n");
        let agent = pipeline_with(&format!(
            "  - id: grill\n    name: Grill\n    type: agent\n    interactive: true\n{field}"
        ));
        let parsed = super::super::parse_pipeline(&agent).unwrap().pipeline;
        let template = parsed.nodes[1].interface_template.clone().unwrap();
        assert_eq!(template.sha256, sha);
        assert_eq!(template.usage_prompt(), Some("Fill it."));
        assert_eq!(
            referenced_templates(&parsed)
                .into_iter()
                .collect::<Vec<_>>(),
            std::slice::from_ref(&sha)
        );
        // Kept on a node that is no longer interactive.
        let quiet = agent.replace("    interactive: true\n", "");
        assert!(
            super::super::parse_pipeline(&quiet).unwrap().pipeline.nodes[1]
                .interface_template
                .is_some()
        );

        let script = pipeline_with(&format!(
            "  - id: run\n    name: Run\n    type: script\n{field}"
        ));
        let refused = super::super::parse_pipeline(&script)
            .unwrap_err()
            .to_string();
        assert!(
            refused.contains("belongs to an agent node only"),
            "{refused}"
        );
        let forged = agent.replace(&sha, "../../etc/passwd");
        let refused = super::super::parse_pipeline(&forged)
            .unwrap_err()
            .to_string();
        assert!(refused.contains("64 lowercase hex digits"), "{refused}");
    }

    #[test]
    fn a_template_sits_beside_the_prompts_of_its_pipeline_file() {
        let sha = "e".repeat(64);
        assert_eq!(
            template_path_beside(Path::new("/r/pipeline.yaml"), &sha),
            Some(PathBuf::from(format!(
                "/r/pipeline.prompts/templates/{sha}.html"
            )))
        );
        assert_eq!(template_path_beside(Path::new("/r/p.yaml"), "../x"), None);
    }

    #[test]
    fn only_a_lowercase_sha256_names_a_stored_template() {
        assert!(is_template_sha256(&"a".repeat(64)));
        assert!(!is_template_sha256(&"A".repeat(64)));
        assert!(!is_template_sha256("../../etc/passwd"));
        assert!(!is_template_sha256(&"a".repeat(63)));
    }
}
