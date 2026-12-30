//! A pipeline's file written outside PDO (ADR-0088): kept as a version
//! « external edit », merged into the shared draft field by field, and told
//! to the participants. The watcher hears of such a write a second later; a
//! Save or an overwrite looks for one before it writes over it.

use std::path::Path;

use tracing::warn;

use super::error::PipelineError;
use super::pipelines::Pipelines;
use super::versions::live_prompts;
use crate::domain::draft::notice::DraftNotice;
use crate::domain::pipeline::parse_pipeline;
use crate::domain::version::{PipelineVersion, PipelineVersionRef, VersionMeta, EXTERNAL_EDIT};

/// A write made outside PDO, just kept.
struct OutsideWrite {
    version: VersionMeta,
    /// The name of the file it changed.
    file: String,
}

/// The last version of a pipeline, once what was written outside PDO is kept.
pub(crate) struct CaughtUp {
    pub last: VersionMeta,
    /// Whether `last` is an outside write nobody had noticed until now.
    pub outside: bool,
}

impl Pipelines {
    /// The file of `id` was written outside PDO (`path`, the file or one of
    /// its prompts): it is kept as a version « external edit », then lands in
    /// the draft field by field, and the participants are told what changed.
    /// A pipeline with no version yet becomes v1, as written.
    pub async fn file_written_outside(&self, id: &str, path: &str) {
        let _one_at_a_time = self.version_writes.lock().await;
        let kept = match self.ensure_versions(id).await {
            Ok(mut listed) => match listed.pop() {
                Some(last) => self
                    .keep_outside_write(id, &last)
                    .await
                    .map(|outside| outside.map_or(last, |outside| outside.version)),
                None => return,
            },
            Err(e) => Err(e),
        };
        match kept {
            Ok(version) => {
                self.tell_outside_write(id, file_name(Path::new(path)), version.reference())
                    .await;
            }
            Err(e) => warn!("pipeline {id} written outside PDO: not kept as a version: {e:?}"),
        }
    }

    /// Before PDO writes over the file of `id`: what was written there
    /// outside PDO and nobody noticed yet is kept, merged into the draft and
    /// told. The merge reads the file, so it cannot wait for the write. The
    /// caller holds `version_writes`.
    pub(crate) async fn catch_up_with_file(&self, id: &str) -> Result<CaughtUp, PipelineError> {
        let last = self
            .ensure_versions(id)
            .await?
            .pop()
            .ok_or(PipelineError::NotFound)?;
        let Some(outside) = self.keep_outside_write(id, &last).await? else {
            return Ok(CaughtUp {
                last,
                outside: false,
            });
        };
        self.tell_outside_write(id, outside.file, outside.version.reference())
            .await;
        Ok(CaughtUp {
            last: outside.version,
            outside: true,
        })
    }

    /// Keep what the file of `id` holds as the version after `last`,
    /// « external edit », with no author. `None` when `last` already holds it
    /// (PDO's own write, or an outside one heard twice), or when it does not
    /// read (a write caught half-way, a conflicted merge: the next write that
    /// reads is kept). The caller holds `version_writes`.
    async fn keep_outside_write(
        &self,
        id: &str,
        last: &VersionMeta,
    ) -> Result<Option<OutsideWrite>, PipelineError> {
        let Some(yaml) = self.registry.read(id) else {
            return Ok(None);
        };
        if parse_pipeline(&yaml).is_err() {
            return Ok(None);
        }
        let prompts = live_prompts(&yaml, &self.registry.prompts(id));
        let held = self
            .versions
            .get(id, last.number)
            .await
            .map_err(PipelineError::Storage)?;
        let file = match held {
            Some(held) if held.yaml == yaml => {
                let changed = held
                    .prompts
                    .keys()
                    .chain(prompts.keys())
                    .find(|node| held.prompts.get(*node) != prompts.get(*node));
                match changed {
                    Some(node) => format!("{node}.md"),
                    None => return Ok(None),
                }
            }
            _ => file_name(&self.registry.path_of(id)),
        };
        let version = PipelineVersion {
            meta: VersionMeta {
                number: last.number + 1,
                title: EXTERNAL_EDIT.to_string(),
                author: None,
                saved_at: pdo_kernel::clock::now_iso(),
                external: true,
            },
            prompts,
            yaml,
        };
        self.versions
            .put(id, &version)
            .await
            .map_err(PipelineError::Storage)?;
        self.events.version_changed(id);
        Ok(Some(OutsideWrite {
            version: version.meta,
            file,
        }))
    }

    /// `file` was written outside PDO, kept as `version`: it lands in the
    /// open draft of `id`, whose participants are told what changed.
    async fn tell_outside_write(&self, id: &str, file: String, version: PipelineVersionRef) {
        if let Some((room, fields)) = self.draft_file_changed(id).await {
            room.notify(DraftNotice::ExternalEdit {
                file,
                version,
                fields,
            });
        }
    }
}

/// The name of the file at `path`, as the participants read it.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.to_string_lossy().into_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}
