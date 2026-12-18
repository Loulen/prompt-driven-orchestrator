//! Pop a session out into an OS terminal window (`POST /sessions/{id}/attach`,
//! `POST /sessions/{run_id}/manager/attach`). The inline xterm.js terminal is
//! primary (ADR-0005); this is the escape hatch.

use std::sync::Arc;

use pdo_kernel::authorization::{authorize, Denied};
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::info;

use crate::application::pilot_guard::authorize_pilot;
use crate::application::ports::{
    projects_of_session, NoRunProjects, RunProjects, TerminalWindow, Tmux,
};
use crate::domain::names::manager_session_name;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachError {
    Refused(Denied),
    /// No terminal of this daemon's tmux has that name, or the Garde de
    /// pilotage of a Session hébergée refused it, concealed: both answer
    /// alike (`404`), so the refusal says nothing of the session.
    NotFound {
        session: String,
    },
    /// The Run has no manager session.
    NoManager {
        session: String,
    },
    Terminal(String),
}

/// The session attached, and the terminal program used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attached {
    pub session: String,
    pub terminal: String,
}

pub struct AttachTerminal {
    tmux: Arc<dyn Tmux>,
    window: Arc<dyn TerminalWindow>,
    host: Arc<dyn ExtensionHost>,
    projects: Arc<dyn RunProjects>,
}

impl AttachTerminal {
    pub fn new(
        tmux: Arc<dyn Tmux>,
        window: Arc<dyn TerminalWindow>,
        host: Arc<dyn ExtensionHost>,
    ) -> Self {
        Self {
            tmux,
            window,
            host,
            projects: Arc::new(NoRunProjects),
        }
    }

    /// The same use case, its Operations in the Projets `projects` gives.
    pub fn with_projects(mut self, projects: Arc<dyn RunProjects>) -> Self {
        self.projects = projects;
        self
    }

    /// Attach a terminal window to `session`, which must be on this
    /// daemon's tmux: the window attaches there.
    pub async fn session(&self, actor: &Actor, session: &str) -> Result<Attached, AttachError> {
        self.authorize(actor, session).await?;
        if !self.tmux.session_exists(session) {
            return Err(AttachError::NotFound {
                session: session.to_string(),
            });
        }
        let terminal = self.open(session)?;
        info!("Attached terminal {terminal} to session {session}");
        Ok(Attached {
            session: session.to_string(),
            terminal,
        })
    }

    /// Attach a terminal window to the Run's manager, which must be running.
    pub async fn manager(&self, actor: &Actor, run_id: &str) -> Result<Attached, AttachError> {
        let session = manager_session_name(run_id);
        self.authorize(actor, &session).await?;
        if !self.tmux.session_exists(&session) {
            return Err(AttachError::NoManager { session });
        }
        let terminal = self.open(&session)?;
        info!("Attached terminal {terminal} to manager session {session}");
        Ok(Attached { session, terminal })
    }

    /// The Garde de pilotage of a Session hébergée, then `session` ×
    /// `attach`: the window it opens drives the terminal.
    async fn authorize(&self, actor: &Actor, session: &str) -> Result<(), AttachError> {
        authorize_pilot(self.host.as_ref(), self.projects.as_ref(), actor, session).map_err(
            |denied| {
                if denied.is_concealed() {
                    AttachError::NotFound {
                        session: session.to_string(),
                    }
                } else {
                    AttachError::Refused(denied)
                }
            },
        )?;
        let operation = Operation::new(ResourceKind::Session, Verb::Action("attach".into()))
            .on(session)
            .in_projects(projects_of_session(self.projects.as_ref(), session).await);
        authorize(self.host.as_ref(), actor, &operation).map_err(AttachError::Refused)
    }

    fn open(&self, session: &str) -> Result<String, AttachError> {
        let attach = self.tmux.attach_command(session);
        self.window
            .open(session, &attach)
            .map_err(|e| AttachError::Terminal(format!("failed to attach: {e}")))
    }
}
