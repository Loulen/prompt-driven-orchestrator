//! Open a Session hébergée for an extension: create its Run (ADR-0092).

use pdo_extension_api::{HostedKind, HostedRefusal, HostedSession, OpenSession};
use pdo_kernel::authorization::authorize;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::info;

use super::Hosted;

/// The action of the `session` Operation that opens a Session hébergée.
pub const OPEN: &str = "open";

/// Why no shell is opened nor relaunched.
const NO_SHELL: &str = "a session has an agent work: a shell is no longer opened";

impl Hosted {
    /// Open `open` for the extension `extension`, on behalf of `actor`: the
    /// Operation `session` × `open` in its Projet, then its Run, which starts
    /// at once or waits for a place (`starting`, its `waiting` saying why).
    pub async fn open(
        &self,
        extension: &str,
        actor: &Actor,
        open: OpenSession,
    ) -> Result<HostedSession, HostedRefusal> {
        if open.key.trim().is_empty() {
            return Err(HostedRefusal::new(400, "a hosted session needs a key"));
        }
        agent_only(open.kind)?;
        let operation = Operation::new(ResourceKind::Session, Verb::Action(OPEN.into()))
            .in_projects(open.project.iter().cloned());
        authorize(self.host.as_ref(), actor, &operation).map_err(HostedRefusal::refused)?;
        self.create(extension, actor, &open).await
    }

    /// Create the Run of `open`, once allowed.
    pub(super) async fn create(
        &self,
        extension: &str,
        actor: &Actor,
        open: &OpenSession,
    ) -> Result<HostedSession, HostedRefusal> {
        let _key = self
            .registry
            .open_key(extension, &open.key)
            .ok_or_else(|| {
                HostedRefusal::new(
                    409,
                    format!("a hosted session `{}` exists already", open.key),
                )
            })?;
        let id = self.runs.open(extension, actor, open).await?;
        info!("Opened hosted session {id} of `{extension}`");
        self.standing(&id)
    }

    /// The session `id` as it now stands.
    pub(super) fn standing(&self, id: &str) -> Result<HostedSession, HostedRefusal> {
        self.registry
            .by_id(id)
            .map(|record| record.session)
            .ok_or_else(|| HostedRefusal::new(404, format!("no hosted session `{id}`")))
    }
}

/// Refuse a kind that is not an agent.
pub(super) fn agent_only(kind: HostedKind) -> Result<(), HostedRefusal> {
    match kind {
        HostedKind::Agent => Ok(()),
        _ => Err(HostedRefusal::new(400, NO_SHELL)),
    }
}
