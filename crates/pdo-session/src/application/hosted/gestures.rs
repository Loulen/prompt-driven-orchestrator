//! Lay a text in the input of a Session hébergée, set its Zoom du terminal,
//! and forget an ended one (ADR-0092).

use pdo_extension_api::{HostedRefusal, HostedSession, HostedSessionForgotten, HostedState};
use pdo_kernel::authorization::{authorize, authorize_entity_read, Denied, EntityRead};
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::info;

use super::Hosted;
use crate::domain::hosted::{terminal_zoom, ZoomOutOfRange};

/// The action of the `session` Operation that lays a text in the input of a
/// Session hébergée.
pub const TYPE: &str = "type";

/// The action of the `session` Operation that forgets a Session hébergée.
pub const FORGET: &str = "forget";

/// The action of the `session` Operation that sets the Zoom du terminal of a
/// Session hébergée.
pub const ZOOM: &str = "zoom";

/// Why the Zoom du terminal of a session was not set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostedZoomError {
    /// No Session hébergée has that name.
    NotFound(String),
    OutOfRange(ZoomOutOfRange),
    /// The Operation `session` × `zoom` was refused.
    Refused(Denied),
    /// Its Run did not record it.
    Failed(HostedRefusal),
}

impl HostedZoomError {
    /// Its HTTP status.
    pub fn status(&self) -> u16 {
        match self {
            Self::NotFound(_) => 404,
            Self::OutOfRange(_) => 400,
            Self::Refused(_) => 403,
            Self::Failed(refusal) => refusal.status,
        }
    }
}

impl std::fmt::Display for HostedZoomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(id) => write!(f, "no hosted session `{id}`"),
            Self::OutOfRange(e) => e.fmt(f),
            Self::Refused(denied) => denied.fmt(f),
            Self::Failed(refusal) => refusal.message.fmt(f),
        }
    }
}

impl Hosted {
    /// Lay `text` in the input of the live session `key` of `extension` on
    /// behalf of `actor`, as one bracketed paste and **without** Enter: it
    /// waits for a person to complete and submit it. The Operation `session`
    /// × `type` on it, in its Projet. The text counts as typed: the Enter
    /// that submits it lifts a declared wait.
    pub async fn type_text(
        &self,
        extension: &str,
        actor: &Actor,
        key: &str,
        text: &str,
    ) -> Result<HostedSession, HostedRefusal> {
        if text.is_empty() {
            return Err(HostedRefusal::new(400, "there is no text to lay"));
        }
        let record = self.recorded(extension, key)?;
        self.authorize(actor, TYPE, &record)?;
        if record.is_set_aside() {
            return Err(HostedRefusal::new(
                409,
                format!("the hosted session `{key}` is set aside: resume it, with your answer"),
            ));
        }
        if !matches!(
            record.session.state,
            HostedState::Running | HostedState::AwaitingUser
        ) {
            return Err(HostedRefusal::new(
                409,
                format!("the hosted session `{key}` is not running"),
            ));
        }
        let (tmux, id, text) = (self.tmux.clone(), record.id().to_string(), text.to_string());
        let pasted = tokio::task::spawn_blocking(move || tmux.paste_without_enter(&id, &text))
            .await
            .unwrap_or(false);
        if !pasted {
            return Err(HostedRefusal::new(
                409,
                format!("the text could not be laid in the hosted session `{key}`"),
            ));
        }
        self.typed.mark(record.id());
        Ok(record.session)
    }

    /// Set the Zoom du terminal of the session `key` of `extension` on
    /// behalf of `actor` (the Host's gesture): see [`Self::zoom_by_id`].
    pub async fn zoom(
        &self,
        extension: &str,
        actor: &Actor,
        key: &str,
        zoom: u16,
    ) -> Result<HostedSession, HostedRefusal> {
        let record = self.recorded(extension, key)?;
        self.zoom_by_id(actor, record.id(), zoom)
            .await
            .map_err(|e| match e {
                HostedZoomError::Refused(denied) => HostedRefusal::refused(denied),
                HostedZoomError::Failed(refusal) => refusal,
                other => HostedRefusal::new(other.status(), other.to_string()),
            })
    }

    /// Set the Zoom du terminal of the session named `id` on behalf of
    /// `actor` (the API's gesture, from any Poste). The Operation `session`
    /// × `zoom` on it, in its Projet, is asked first: a refused caller learns
    /// nothing of the session. Then a name no Session hébergée has is
    /// `NotFound` and a zoom out of range `OutOfRange`; otherwise its Zoom du
    /// terminal is `zoom` percent, recorded and published: every terminal on
    /// it follows. Live or ended, agent or shell.
    pub async fn zoom_by_id(
        &self,
        actor: &Actor,
        id: &str,
        zoom: u16,
    ) -> Result<HostedSession, HostedZoomError> {
        let operation = Operation::new(ResourceKind::Session, Verb::Action(ZOOM.into()))
            .on(id)
            .in_projects(self.registry.projects_of(id));
        authorize(self.host.as_ref(), actor, &operation).map_err(HostedZoomError::Refused)?;
        let not_found = || HostedZoomError::NotFound(id.to_string());
        let record = self.registry.by_id(id).ok_or_else(not_found)?;
        terminal_zoom(zoom).map_err(HostedZoomError::OutOfRange)?;
        if let Some(run) = &record.run {
            if record.session.terminal_zoom != zoom {
                self.runs
                    .zoom(&run.run_id, actor, zoom)
                    .await
                    .map_err(HostedZoomError::Failed)?;
            }
            return self.standing(id).map_err(|_| not_found());
        }
        let now = pdo_kernel::clock::now_iso();
        // Forgotten in between: there is nothing left to zoom.
        let (record, _) = self
            .registry
            .update(id, |r| r.zoom(zoom, &now).unwrap_or(false))
            .ok_or_else(not_found)?;
        Ok(record.session)
    }

    /// The Zoom du terminal of the session named `id`, for `actor`: `None`
    /// for a name no Session hébergée has (its terminal is at 100 %) or that
    /// a concealed refusal hides, the refusal when `actor` may not run
    /// `session` × `read` on it.
    pub fn zoom_of(&self, actor: &Actor, id: &str) -> Result<Option<u16>, Denied> {
        let Some(record) = self.registry.by_id(id) else {
            return Ok(None);
        };
        let read = Operation::new(ResourceKind::Session, Verb::Read)
            .on(record.id())
            .in_projects(record.projects());
        match authorize_entity_read(self.host.as_ref(), actor, &read)? {
            EntityRead::Shown => Ok(Some(record.session.terminal_zoom)),
            EntityRead::AsUnknown => Ok(None),
        }
    }

    /// Forget the ended session `key` of `extension` on behalf of `actor`:
    /// the Operation `session` × `forget` on it, in its Projet, then its
    /// Run (its log, its files, its Artefacts live) is
    /// erased, and the forgetting published. Its key is free again.
    pub async fn forget(
        &self,
        extension: &str,
        actor: &Actor,
        key: &str,
    ) -> Result<HostedSession, HostedRefusal> {
        let record = self.recorded(extension, key)?;
        self.authorize(actor, FORGET, &record)?;
        let not_ended = || {
            HostedRefusal::new(
                409,
                format!("the hosted session `{key}` is not ended: terminate it first"),
            )
        };
        if record.is_live() {
            return Err(not_ended());
        }
        match &record.run {
            // The Run refuses one relaunched in between.
            Some(run) => self.runs.forget(&run.run_id).await?,
            // Taken under the registry's lock: a relaunch in between keeps it.
            None => {
                self.registry
                    .take_ended(record.id())
                    .ok_or_else(not_ended)?;
            }
        }
        self.registry.forget(record.id());
        self.forget_live(record.id());
        self.registry.announce(
            &record,
            HostedSessionForgotten::new(record.session.clone()).to_event(),
        );
        info!("Forgot hosted session {}", record.id());
        Ok(record.session)
    }
}
