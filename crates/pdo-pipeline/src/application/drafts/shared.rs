//! `pdo pipeline draft show | save`: an Acteur reads and writes the shared
//! draft of a pipeline from a command line (ADR-0088), the one the editor and
//! every open canvas show. Same rights as the editor: reading needs to read
//! the pipeline, writing to update it.
//!
//! It goes through the library assistant's seat in the draft: the write is
//! signed by the Acteur, told the participants as a write from the command
//! line, merged field by field from what it last read, live
//! on every canvas. It never freezes a version: a human saves the draft.

use std::collections::HashMap;

use pdo_kernel::{Actor, Operation, ResourceKind, Verb};

use super::assistant::{AssistantDraft, DraftWriter};
use crate::application::error::PipelineError;
use crate::application::pipelines::Pipelines;
use crate::domain::pipeline::parse_pipeline;

/// What a write from the command line did to the draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftWritten {
    /// The fields that changed, empty when the draft held all of it.
    pub fields: Vec<String>,
    /// The warnings of the YAML written, the draft's now.
    pub diagnostics: Vec<String>,
}

impl Pipelines {
    /// The shared draft of `id` as `actor` reads it: its YAML (the file's
    /// while the draft has no change) and the prompts of its nodes.
    pub async fn read_draft(
        &self,
        actor: &Actor,
        id: &str,
    ) -> Result<AssistantDraft, PipelineError> {
        self.authorize(
            actor,
            Operation::new(ResourceKind::Pipeline, Verb::Read).on(id),
        )?;
        self.assistant_read(actor, id).await
    }

    /// Write `yaml` and `prompts` (a node left out keeps its prompt) into the
    /// shared draft of `id`, as `actor`: the fields that changed, and the
    /// warnings of the YAML (an edge to a node it does not define, …) that
    /// `pdo pipeline save` will meet.
    ///
    /// Refused before anything moves: a YAML that does not parse, a prompt
    /// for a node the YAML does not define. A file that does not parse has
    /// no draft ([`PipelineError::NoDraft`]). The Acteur does not stay seated
    /// in the draft once its write landed.
    pub async fn write_draft(
        &self,
        actor: &Actor,
        id: &str,
        yaml: &str,
        prompts: &HashMap<String, String>,
    ) -> Result<DraftWritten, PipelineError> {
        self.authorize(
            actor,
            Operation::new(ResourceKind::Pipeline, Verb::Update).on(id),
        )?;
        let parsed = parse_pipeline(yaml)?;
        let mut strangers: Vec<&str> = prompts
            .keys()
            .filter(|node| !parsed.pipeline.nodes.iter().any(|n| &n.id == *node))
            .map(String::as_str)
            .collect();
        if !strangers.is_empty() {
            strangers.sort_unstable();
            return Err(PipelineError::BadRequest(format!(
                "no node {} in the pipeline: a prompt needs one",
                strangers.join(", ")
            )));
        }
        let saved = self
            .save_into_draft(actor, id, yaml, prompts, DraftWriter::CommandLine)
            .await;
        self.assistant_left(actor, id).await;
        Ok(DraftWritten {
            fields: saved?.fields,
            diagnostics: parsed.diagnostics.into_iter().map(|d| d.message).collect(),
        })
    }
}
