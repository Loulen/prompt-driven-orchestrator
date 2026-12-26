//! The outside writer's seat in a shared draft (ADR-0088): a writer outside
//! the canvas (`pdo pipeline draft save`, an agent's command line) reads the
//! draft and saves into it as a participant of its Actor, seated with the
//! participant flag `assistant` (an agent, on the canvas), live for everyone. It never writes the file: a human saves
//! the draft as a version. The library assistant that first sat here is gone
//! (CORE-536); the support agent's pipeline-doctor skill writes through the
//! command line.
//!
//! The writer sends the whole template. What lands in the draft is what it
//! changed since it last read (or saved) the draft, field by field: what a
//! participant changed meanwhile, elsewhere, stays. It is told the fields that
//! changed in the draft, not those it asked for.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Weak};

use pdo_kernel::Actor;
use serde_json::Value;
use tracing::warn;

use super::room::Room;
use crate::application::editor_json::editor_json;
use crate::application::error::PipelineError;
use crate::application::pipelines::Pipelines;
use crate::application::queries::PipelineDetail;
use crate::domain::draft::notice::DraftNotice;
use crate::domain::draft::presence::{
    DraftParticipant, PresenceSelection, PresenceState, SelectionKind,
};
use crate::domain::draft::yaml::file_yaml;
use crate::domain::draft::DraftContent;
use crate::domain::pipeline::parse_pipeline;

/// The draft as a writer outside the canvas reads it: the template's YAML
/// and the prompts of its nodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideDraft {
    pub yaml: String,
    pub prompts: BTreeMap<String, String>,
}

/// Where an assistant sits: the draft, and its connection there.
pub(super) type OutsideSeat = (Weak<Room>, u64);

impl Pipelines {
    /// The draft of `id` as `actor`'s writer outside the canvas reads it:
    /// the file itself while the draft has no change, else the draft written
    /// as YAML.
    pub async fn outside_read(
        &self,
        actor: &Actor,
        id: &str,
    ) -> Result<OutsideDraft, PipelineError> {
        let _seating = self.drafts.seating.lock().await;
        let room = match self.open_draft(id).await {
            Ok(room) => room,
            // No draft for a file that does not read: the file itself.
            Err(PipelineError::Invalid(_)) => {
                let yaml = self.registry.read(id).ok_or(PipelineError::NotFound)?;
                let prompts = self.registry.prompts(id).into_iter().collect();
                self.assistant_bases()
                    .remove(&(actor.clone(), id.to_string()));
                return Ok(OutsideDraft { yaml, prompts });
            }
            Err(e) => return Err(e),
        };
        let read = self.read_for_assistant(id, &room);
        self.close_if_empty(&room);
        let (yaml, base) = read?;
        let prompts = base.prompts.clone();
        self.assistant_bases()
            .insert((actor.clone(), id.to_string()), base);
        Ok(OutsideDraft { yaml, prompts })
    }

    fn read_for_assistant(
        &self,
        id: &str,
        room: &Room,
    ) -> Result<(String, DraftContent), PipelineError> {
        if room.changes() == 0 {
            let yaml = self.registry.read(id).ok_or(PipelineError::NotFound)?;
            return Ok((yaml, room.baseline()));
        }
        let content = room.content();
        let plain = plain_yaml(&content)?;
        // What it reads back the same way: its save then differs from it by
        // its own changes only.
        let base = match self.assistant_content(id, &plain, content.prompts.clone()) {
            Ok(base) => base,
            Err(e) => {
                warn!("draft of pipeline {id}: does not read back for the assistant: {e:?}");
                return Ok((plain, content));
            }
        };
        // In the shape of a file when it reads back as the plain writing does.
        let as_file = file_yaml(&content.pipeline);
        let reads_back = self
            .assistant_content(id, &as_file, content.prompts.clone())
            .is_ok_and(|read| read == base);
        Ok((if reads_back { as_file } else { plain }, base))
    }

    /// Save `yaml` and `prompts` (by node id; a node left out keeps its
    /// prompt) into the draft of `id`, as `actor`, whom the caller asked the
    /// Autorisation d'opération about: the fields that changed, which the
    /// participants are told as a write from the command line. A file that
    /// does not read has no draft: the write is refused
    /// ([`PipelineError::NoDraft`]).
    pub(super) async fn save_into_draft(
        &self,
        actor: &Actor,
        id: &str,
        yaml: &str,
        prompts: &HashMap<String, String>,
    ) -> Result<Vec<String>, PipelineError> {
        let _seating = self.drafts.seating.lock().await;
        let room = match self.open_draft(id).await {
            Ok(room) => room,
            Err(PipelineError::Invalid(_)) => return Err(PipelineError::NoDraft),
            Err(e) => return Err(e),
        };
        let saved = self
            .save_as_assistant(actor, id, &room, (yaml, prompts))
            .await;
        self.close_if_empty(&room);
        saved
    }

    async fn save_as_assistant(
        &self,
        actor: &Actor,
        id: &str,
        room: &Arc<Room>,
        (yaml, prompts): (&str, &HashMap<String, String>),
    ) -> Result<Vec<String>, PipelineError> {
        let key = (actor.clone(), id.to_string());
        let base = match self.assistant_bases().get(&key) {
            Some(base) => base.clone(),
            None => room.baseline(),
        };
        let mut merged = base.prompts.clone();
        merged.extend(
            prompts
                .iter()
                .map(|(node, text)| (node.clone(), text.clone())),
        );
        let target = self.assistant_content(id, yaml, merged)?;
        self.assistant_bases().insert(key, target.clone());
        if base == target {
            return Ok(Vec::new());
        }
        let connection = self.seat_assistant(actor, room);
        room.present(
            connection,
            PresenceState {
                selection: first_changed_node(&base, &target).map(|id| PresenceSelection {
                    kind: SelectionKind::Node,
                    id,
                }),
                typing: None,
            }
            .bounded(),
        );
        let fields = room.change_as(connection, &base, &target, |held| {
            self.read_back(id, held).ok()
        });
        self.drafts.persist(room).await;
        self.announce(room);
        // Nothing to tell when the draft held all of it already.
        if !fields.is_empty() {
            room.notify(DraftNotice::CommandLine {
                actor: actor.clone(),
                display: self.host().display_name(actor),
                fields: fields.clone(),
            });
        }
        Ok(fields)
    }

    /// `actor`'s writer outside the canvas is done with the pipeline `id`: it
    /// leaves the draft of `id` if it sits there. What it read is kept for
    /// its next write.
    pub async fn outside_left(&self, actor: &Actor, id: &str) {
        let _seating = self.drafts.seating.lock().await;
        let seat = {
            let mut seats = self.outside_seats();
            let there = seats
                .get(actor)
                .and_then(|(room, _)| room.upgrade())
                .is_none_or(|room| room.id() == id);
            if there {
                seats.remove(actor)
            } else {
                None
            }
        };
        if let Some((room, connection)) = seat {
            if let Some(room) = room.upgrade() {
                self.unseat_assistant(&room, connection);
            }
        }
    }

    /// The connection `actor`'s assistant has in `room`, seated there (and
    /// out of any other draft) the first time. The caller holds `seating`.
    fn seat_assistant(&self, actor: &Actor, room: &Arc<Room>) -> u64 {
        let seated = self.outside_seats().get(actor).cloned();
        if let Some((previous, connection)) = seated {
            match previous.upgrade() {
                Some(previous) if Arc::ptr_eq(&previous, room) && room.is_seated(connection) => {
                    return connection;
                }
                Some(previous) => self.unseat_assistant(&previous, connection),
                None => {}
            }
        }
        let connection = self
            .drafts
            .next_connection
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        room.seat(
            connection,
            DraftParticipant {
                connection: connection.to_string(),
                actor: actor.clone(),
                display: self.host().display_name(actor),
                can_write: true,
                assistant: true,
                presence: PresenceState::default(),
            },
        );
        self.outside_seats()
            .insert(actor.clone(), (Arc::downgrade(room), connection));
        self.announce(room);
        connection
    }

    fn unseat_assistant(&self, room: &Arc<Room>, connection: u64) {
        if !room.is_seated(connection) {
            return;
        }
        room.unseat(connection);
        self.announce(room);
        self.close_if_empty(room);
    }

    /// `content`, a draft of `id`, as its YAML reads back: the fields a reader
    /// defaults stated or left out as it does. Every prompt stays.
    fn read_back(&self, id: &str, content: &DraftContent) -> Result<DraftContent, PipelineError> {
        let read = self.assistant_content(id, &plain_yaml(content)?, BTreeMap::new())?;
        Ok(DraftContent {
            pipeline: read.pipeline,
            prompts: content.prompts.clone(),
        })
    }

    /// `yaml` and `prompts` as the draft of `id` holds them; the prompts of
    /// nodes the YAML does not define are dropped.
    fn assistant_content(
        &self,
        id: &str,
        yaml: &str,
        mut prompts: BTreeMap<String, String>,
    ) -> Result<DraftContent, PipelineError> {
        let parsed = parse_pipeline(yaml)?;
        prompts.retain(|node, _| parsed.pipeline.nodes.iter().any(|n| &n.id == node));
        let detail = PipelineDetail {
            id: id.to_string(),
            path: self.registry.path_of(id),
            yaml: yaml.to_string(),
            pipeline: parsed.pipeline,
            prompts: HashMap::new(),
            diagnostics: Vec::new(),
        };
        let pipeline =
            editor_json(&detail).map_err(|e| PipelineError::BadRequest(e.to_string()))?;
        Ok(DraftContent::new(pipeline, prompts))
    }

    fn assistant_bases(&self) -> std::sync::MutexGuard<'_, HashMap<(Actor, String), DraftContent>> {
        self.drafts
            .assistant_bases
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn outside_seats(&self) -> std::sync::MutexGuard<'_, HashMap<Actor, OutsideSeat>> {
        self.drafts
            .outside_seats
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The pipeline of `content` as YAML, every field the draft holds stated.
fn plain_yaml(content: &DraftContent) -> Result<String, PipelineError> {
    serde_yaml::to_string(&content.pipeline).map_err(|e| PipelineError::BadRequest(e.to_string()))
}

/// The first node of `after` that differs from `before` (or whose prompt
/// does): where the assistant shows on the canvas.
fn first_changed_node(before: &DraftContent, after: &DraftContent) -> Option<String> {
    let nodes = |content: &DraftContent| -> Vec<Value> {
        content.pipeline["nodes"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    };
    let old = nodes(before);
    nodes(after).into_iter().find_map(|node| {
        let id = node["id"].as_str()?.to_string();
        let was = old.iter().find(|n| n["id"] == node["id"]);
        let changed = was != Some(&node) || before.prompts.get(&id) != after.prompts.get(&id);
        changed.then_some(id)
    })
}
