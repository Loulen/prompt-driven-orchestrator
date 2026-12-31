//! Append one event to a Run's log, then announce it on the bus.
//!
//! A transition of the Run, never an actor's gesture: the daemon, the
//! scheduler and the agents' completions reach it once the use case that
//! decided the transition has asked whatever it had to ask. It does not ask
//! the Autorisation d'opération (D10).

use std::sync::Arc;

use pdo_kernel::event_bus::EventBus;
use tracing::{info, warn};

use crate::application::ports::EventStore;
use crate::application::session_run::book::SessionBook;
use crate::domain::event::{Event, EventKind};
use crate::domain::projection::project;
use crate::domain::run_names::RunNameBook;
use crate::domain::run_projects::RunProjects;
use crate::domain::run_worktrees::RunWorktreeBook;
use crate::domain::transition_guard::{validate_transition, RejectReason, Verdict};

/// The refusal of the transition guard, as the error of an append: an emitter
/// that can answer one of its reasons reads it (`downcast_ref`).
#[derive(Debug)]
pub struct TransitionRejected {
    pub kind: EventKind,
    pub reason: RejectReason,
}

impl std::fmt::Display for TransitionRejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "transition rejected ({:?}): {}", self.kind, self.reason)
    }
}

impl std::error::Error for TransitionRejected {}

/// What became of an event handed to [`AppendEvent::execute`]. An emitter whose
/// next write depends on this one reads it: a no-op settles nothing, and the
/// tail belongs to whoever wrote the event first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Appended {
    /// Stored, then published.
    Written,
    /// Nothing to do, by the transition guard or because the log moved on
    /// ([`AppendEvent::execute_after`]): neither stored nor published.
    NoOp { reason: String },
}

pub struct AppendEvent {
    store: Arc<dyn EventStore>,
    bus: Arc<dyn EventBus>,
    run_names: Arc<RunNameBook>,
    /// Held from the read of a Résumé to the update of the names and the
    /// worktrees: of two concurrent appends on a Run, the last to refresh
    /// reads the Résumé of both, so a stale entry never overwrites a fresher
    /// one.
    books_refresh: tokio::sync::Mutex<()>,
    /// The Projet of each Run (API 0.36): a `RunStarted` records its own.
    run_projects: Arc<RunProjects>,
    /// The repository of each Run and whether it is archived (API 0.38),
    /// refreshed with the names, under the same lock.
    run_worktrees: Arc<RunWorktreeBook>,
    /// The sessions of the extensions, which follow the log of their Run.
    sessions: Arc<SessionBook>,
}

impl AppendEvent {
    pub fn new(
        store: Arc<dyn EventStore>,
        bus: Arc<dyn EventBus>,
        run_names: Arc<RunNameBook>,
        run_projects: Arc<RunProjects>,
        run_worktrees: Arc<RunWorktreeBook>,
        sessions: Arc<SessionBook>,
    ) -> Self {
        Self {
            store,
            bus,
            run_names,
            books_refresh: tokio::sync::Mutex::new(()),
            run_projects,
            run_worktrees,
            sessions,
        }
    }

    /// Append `event` and publish it.
    ///
    /// Transition-guard backstop: every node lifecycle event is validated
    /// against the freshly projected state, so no emitter can bypass the
    /// guard. It protects only the log: an emitter with side effects (spawn,
    /// merge) must also validate before acting. A no-op verdict appends
    /// nothing and is not an error ([`Appended::NoOp`]); a rejection is.
    ///
    /// The single point that names, on the events of a gesture, the Actor
    /// who made it ([`crate::application::gesture`]), and the one that
    /// records the Projet of a Run that starts (API 0.36): once the event is
    /// stored, before the bus announces it, so whoever hears of the Run can
    /// read its Projet.
    pub async fn execute(&self, event: &Event) -> anyhow::Result<Appended> {
        self.write(event, None).await
    }

    /// [`Self::execute`], for an event decided on a log whose last event was
    /// `last`: a no-op once another writer appended to it, however close.
    pub async fn execute_after(&self, event: &Event, last: i64) -> anyhow::Result<Appended> {
        self.write(event, Some(last)).await
    }

    async fn write(&self, event: &Event, last: Option<i64>) -> anyhow::Result<Appended> {
        let stamped = crate::application::gesture::stamped(event);
        let event = stamped.as_ref().unwrap_or(event);
        if event.is_node_transition() || event.kind == EventKind::RunCompleted {
            let events = self.store.events(&event.run_id).await?;
            match validate_transition(project(&events).as_ref(), event) {
                Verdict::Allow => {}
                Verdict::NoOp { reason } => {
                    info!("append_event no-op ({:?}): {reason}", event.kind);
                    return Ok(Appended::NoOp { reason });
                }
                Verdict::Reject { reason } => {
                    return Err(TransitionRejected {
                        kind: event.kind.clone(),
                        reason,
                    }
                    .into());
                }
            }
        }
        match last {
            None => self.store.append(event).await?,
            Some(last) if self.store.append_after(event, last).await? => {}
            Some(_) => {
                let reason = "the log moved on since it was read".to_string();
                info!("append_event no-op ({:?}): {reason}", event.kind);
                return Ok(Appended::NoOp { reason });
            }
        }
        self.refresh_run_books(event).await;
        if let Some(project_id) = event.started_project_id() {
            self.run_projects.record(&event.run_id, project_id);
        }
        self.sessions.note(event).await;
        self.bus.publish(event.bus_message());
        Ok(Appended::Written)
    }

    /// Keep the names (API 0.37) and the worktree (API 0.38) an extension
    /// reads up to date with the Résumé of a Run that started, was renamed or
    /// archived (an archived Run keeps its names, 0.48), before anyone hears
    /// of it. A Résumé that cannot be read forgets them: the caller shows the
    /// ids rather than a stale name, and finds no worktree rather than one
    /// that was archived.
    async fn refresh_run_books(&self, event: &Event) {
        if !matches!(
            event.kind,
            EventKind::RunStarted | EventKind::RunRenamed | EventKind::RunArchived
        ) {
            return;
        }
        let _refreshing = self.books_refresh.lock().await;
        match self.store.summary(&event.run_id).await {
            Ok(Some(summary)) => {
                self.run_names.apply(&summary);
                self.run_worktrees.apply(&summary);
            }
            Ok(None) => {
                self.run_names.remove(&event.run_id);
                self.run_worktrees.remove(&event.run_id);
            }
            Err(e) => {
                warn!(
                    "the names and the worktree of run {} are forgotten: {e}",
                    event.run_id
                );
                self.run_names.remove(&event.run_id);
                self.run_worktrees.remove(&event.run_id);
            }
        }
    }
}
