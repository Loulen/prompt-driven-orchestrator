//! Relaunch an ended Session hébergée, and change the configuration it will
//! relaunch with (ADR-0092).

use pdo_extension_api::{HostedConfig, HostedRefusal, HostedSession, OpenSession};
use pdo_kernel::authorization::{authorize, Denied};
use pdo_kernel::{Actor, Verb};
use tracing::{info, warn};

use super::open::agent_only;
use super::Hosted;
use crate::application::pilot_guard::{authorize_guard, PILOTING};
use crate::domain::hosted::HostedRecord;

/// The action of the `session` Operation that relaunches a Session hébergée.
pub const RELAUNCH: &str = "relaunch";

/// The action of the `session` Operation that changes the configuration of a
/// Session hébergée.
pub const CONFIGURE: &str = "configure";

impl Hosted {
    /// Relaunch the ended session `key` of `extension` on behalf of `actor`,
    /// who now starts it: the Operation `session` × `relaunch` on it, in its
    /// Projet, then its Run starts again, at once or once there is a place for
    /// it. Its agent resumes its conversation when its harness allows it, and
    /// starts a new one otherwise. A launch that fails ends it again
    /// (`exited`); its record stays.
    pub async fn relaunch(
        &self,
        extension: &str,
        actor: &Actor,
        key: &str,
    ) -> Result<HostedSession, HostedRefusal> {
        let record = self.recorded(extension, key)?;
        self.authorize(actor, RELAUNCH, &record)?;
        self.relaunch_record(actor, record).await
    }

    /// Relaunch `record` on behalf of `actor`, once allowed: see
    /// [`Self::relaunch`].
    pub(super) async fn relaunch_record(
        &self,
        actor: &Actor,
        record: HostedRecord,
    ) -> Result<HostedSession, HostedRefusal> {
        agent_only(record.session.kind)?;
        let key = &record.session.key;
        let not_ended = || {
            HostedRefusal::new(
                409,
                format!("the hosted session `{key}` is not ended: terminate it first"),
            )
        };
        if record.is_live() {
            return Err(not_ended());
        }
        let Some(run) = &record.run else {
            let taken = self
                .registry
                .take_ended(record.id())
                .ok_or_else(not_ended)?;
            return self.take_over(actor, taken).await;
        };
        self.runs.relaunch(&run.run_id, actor).await?;
        info!("Relaunched hosted session {}", record.id());
        self.standing(record.id())
    }

    /// Open the Run that takes over `record`, a session a daemon before the
    /// Runs de session recorded: under the same key, in the same folder, with
    /// a new conversation. The record stays as it was when no Run opens.
    async fn take_over(
        &self,
        actor: &Actor,
        record: HostedRecord,
    ) -> Result<HostedSession, HostedRefusal> {
        let old = &record.session;
        let mut open = OpenSession::agent(&old.key)
            .with_config(old.config.clone())
            .in_folder(old.folder.clone());
        open.project = old.project.clone();
        open.pilot_guard = old.pilot_guard.clone();
        let opened = match self.create(&old.extension, actor, &open).await {
            Ok(session) => session,
            Err(refusal) => {
                self.registry.put_back(record);
                return Err(refusal);
            }
        };
        // At once: the key is the Run's from here on, whatever follows.
        self.registry.store().remove(record.id());
        self.forget_live(record.id());
        info!("Hosted session {} is now {}", record.id(), opened.id);
        if let (Some(run_id), true) = (&opened.run_id, opened.terminal_zoom != old.terminal_zoom) {
            if let Err(e) = self.runs.zoom(run_id, actor, old.terminal_zoom).await {
                warn!("hosted session {}: its zoom is lost: {e}", opened.id);
            }
        }
        self.standing(&opened.id)
    }

    /// Change the configuration of the agent session `key` of `extension` on
    /// behalf of `actor`: the Operation `session` × `configure` on it, in its
    /// Projet. `config` replaces the whole configuration. Its process keeps
    /// the one it was launched with; the new one applies at its next relaunch
    /// (an initial prompt, only when that relaunch starts a new
    /// conversation).
    pub async fn configure(
        &self,
        extension: &str,
        actor: &Actor,
        key: &str,
        config: HostedConfig,
    ) -> Result<HostedSession, HostedRefusal> {
        let record = self.recorded(extension, key)?;
        self.authorize(actor, CONFIGURE, &record)?;
        self.configure_record(actor, record, config).await
    }

    /// Change the configuration of `record` on behalf of `actor`, once
    /// allowed: see [`Self::configure`].
    pub(super) async fn configure_record(
        &self,
        actor: &Actor,
        record: HostedRecord,
        config: HostedConfig,
    ) -> Result<HostedSession, HostedRefusal> {
        agent_only(record.session.kind)?;
        if let Some(name) = config.harness.as_deref() {
            if !self.runs.knows_harness(name).await {
                return Err(HostedRefusal::new(400, format!("unknown harness `{name}`")));
            }
        }
        match &record.run {
            Some(run) => self.runs.configure(&run.run_id, actor, &config).await?,
            None => {
                let now = pdo_kernel::clock::now_iso();
                self.registry
                    .update(record.id(), |r| r.configure(config, actor, &now));
            }
        }
        self.standing(record.id())
    }

    /// The session `key` of `extension`, or `404`.
    pub(super) fn recorded(
        &self,
        extension: &str,
        key: &str,
    ) -> Result<HostedRecord, HostedRefusal> {
        self.registry
            .find(extension, key)
            .ok_or_else(|| no_key(key))
    }

    /// The Operation `session` × `action` on `record`, in its Projet, for
    /// `actor`; `403` when it is refused.
    pub(super) fn authorize(
        &self,
        actor: &Actor,
        action: &str,
        record: &HostedRecord,
    ) -> Result<(), HostedRefusal> {
        self.allowed(actor, action, record.id())
            .map_err(HostedRefusal::refused)
    }

    /// The Operation `session` × `action` on the session named `id`, in the
    /// Projet of its record (in none for a name not recorded), for `actor`.
    /// A gesture its Garde de pilotage guards ([`PILOTING`]) asks it first,
    /// as the extension wrote it.
    pub(super) fn allowed(&self, actor: &Actor, action: &str, id: &str) -> Result<(), Denied> {
        self.guard_allows(actor, action, id)?;
        self.core_allows(actor, action, id)
    }

    /// The Garde de pilotage of the session named `id`, for a gesture
    /// `action` it guards ([`PILOTING`]); always allowed for any other
    /// gesture, or a session without one.
    pub(super) fn guard_allows(&self, actor: &Actor, action: &str, id: &str) -> Result<(), Denied> {
        if !PILOTING.contains(&action) {
            return Ok(());
        }
        let guard = self.registry.pilot_guard_of(id);
        authorize_guard(self.host.as_ref(), actor, guard.as_ref())
    }

    /// The core's own Operation `session` × `action` on the session named `id`.
    pub(super) fn core_allows(&self, actor: &Actor, action: &str, id: &str) -> Result<(), Denied> {
        let operation = self.registry.operation_on(id, Verb::Action(action.into()));
        authorize(self.host.as_ref(), actor, &operation)
    }
}

/// The refusal for a key no session has.
pub(super) fn no_key(key: &str) -> HostedRefusal {
    HostedRefusal::new(404, format!("no hosted session `{key}`"))
}
