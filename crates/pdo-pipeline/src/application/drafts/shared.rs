//! `pdo pipeline draft show | save`: an Acteur reads and writes the shared
//! draft of a pipeline from a command line (ADR-0088), the one the editor and
//! every open canvas show. Same rights as the editor: reading needs to read
//! the pipeline, writing to update it.
//!
//! It goes through the library assistant's seat in the draft: the write is
//! signed by the Acteur, merged field by field from what it last read, live
//! on every canvas. It never freezes a version: a human saves the draft.

use std::collections::HashMap;

use pdo_kernel::{Actor, Operation, ResourceKind, Verb};

use super::assistant::AssistantDraft;
use crate::application::error::PipelineError;
use crate::application::pipelines::Pipelines;
use crate::domain::pipeline::parse_pipeline;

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
    /// shared draft of `id`, as `actor`. The fields that changed.
    ///
    /// A YAML that does not parse is refused before anything moves; a file
    /// that does not parse has no draft ([`PipelineError::NoDraft`]). The
    /// Acteur does not stay seated in the draft once its write landed.
    pub async fn write_draft(
        &self,
        actor: &Actor,
        id: &str,
        yaml: &str,
        prompts: &HashMap<String, String>,
    ) -> Result<Vec<String>, PipelineError> {
        self.authorize(
            actor,
            Operation::new(ResourceKind::Pipeline, Verb::Update).on(id),
        )?;
        parse_pipeline(yaml)?;
        let saved = self.save_into_draft(actor, id, yaml, prompts, false).await;
        self.assistant_left(actor, id).await;
        Ok(saved?.fields)
    }
}
