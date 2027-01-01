//! Opening a Run de session: what its extension asks for, made the request of
//! a Run (`Runs::start_run`), and where it works.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Context;
use pdo_extension_api::{HostedFolder, HostedRefusal, OpenSession};
use pdo_kernel::Actor;
use pdo_session::domain::workplace::{workplace, FolderError, FolderLookup, Workplace};
use pdo_workspace::domain::project::Project;

use super::project::holds;
use super::request::CreateRunRequest;
use super::target::{Launchable, Refusal};
use crate::application::paths::{run_scoped_pipeline_path, run_scoped_prompts_dir};
use crate::domain::session_run::{self, SessionRun};
use crate::domain::state::SandboxMode;
use crate::Runs;

/// A creation's refusal, as an extension reads it.
fn hosted_refusal((status, body): Refusal) -> HostedRefusal {
    let said = body["error"].as_str().or_else(|| body["message"].as_str());
    let said = said.unwrap_or("the session could not be opened");
    HostedRefusal::new(status.as_u16(), said)
}

fn bad(message: impl Into<String>) -> HostedRefusal {
    HostedRefusal::new(400, message)
}

/// The pipeline of the Run of `session`, which no registry holds.
pub(super) fn launchable(session: &SessionRun) -> Result<Launchable, Refusal> {
    let yaml = session_run::pipeline_yaml(&session.run_name());
    let pipeline = session_run::pipeline_of(&yaml).map_err(super::target::bad_request)?;
    Ok(Launchable {
        pipeline,
        pipeline_path: PathBuf::new(),
        version: None,
        written: Some(yaml),
    })
}

/// Write `yaml` as the pipeline of the Run in `run_dir`.
pub(super) fn write_pipeline(run_dir: &Path, yaml: &str) -> anyhow::Result<()> {
    std::fs::create_dir_all(run_scoped_prompts_dir(run_dir)).context("create prompts dir")?;
    std::fs::write(run_scoped_pipeline_path(run_dir), yaml).context("write pipeline yaml")
}

impl Runs {
    /// Create the Run of the session `open` asks for, and start it when there
    /// is a place for it. Its id. No Operation is asked: the session context
    /// did.
    pub(crate) async fn create_session_run(
        self: &Arc<Self>,
        extension: &str,
        actor: &Actor,
        open: &OpenSession,
    ) -> Result<String, HostedRefusal> {
        if let Some(name) = open.config.harness.as_deref() {
            if !self.knows_harness(name).await {
                return Err(bad(format!("unknown harness `{name}`")));
            }
        }
        if let Some(refused) = open.display_refusal() {
            return Err(bad(refused));
        }
        let project = match open.project.as_deref() {
            Some(id) => self.projects.project(id).await.map_err(|e| {
                tracing::error!("the Projets cannot be read: {e}");
                HostedRefusal::new(500, "project store unavailable")
            })?,
            None => None,
        };
        let open = &chosen(open, project.as_ref());
        let path_refused = self.path_refused();
        let place = workplace(
            &open.folder,
            open.project.as_deref(),
            path_refused.is_some(),
        )
        .map_err(|e| match e {
            FolderError::Relative(path) => bad(format!(
                "a hosted session's folder is absolute, not `{path}`"
            )),
            FolderError::NoProject => bad("a repository of a project was asked for, in none"),
            FolderError::UnderFloor => {
                HostedRefusal::new(409, path_refused.clone().unwrap_or_default())
            }
        })?;
        let mut req = CreateRunRequest::empty();
        req.project_id = open.project.clone();
        req.created_by = Some(actor.clone());
        req.auto_name = Some(false);
        req.agent_choice = self.session_agent_choice(&open.config).await;
        let mut in_place = None;
        match self.found(place, project.as_ref())? {
            Found::Folder(folder) => {
                in_place = Some(folder);
                req.no_repo = true;
                // No floor stands here, and none is wanted: the agent works in
                // a folder of the machine, as its person does.
                req.sandbox = Some(SandboxMode::Off);
            }
            Found::Empty => req.no_repo = true,
            Found::Copy { repository, branch } => {
                req.target_repo = Some(repository);
                req.source_branch = branch;
                self.prepare_source_branches(actor, &mut req, false)
                    .await
                    .map_err(hosted_refusal)?;
            }
        }
        let session = SessionRun::new(extension, open, in_place);
        req.name = Some(session.run_name());
        req.session = Some(session);
        Box::pin(self.start_run(req, Vec::new(), None))
            .await
            .map_err(hosted_refusal)
    }

    /// Where `place` is: its folder on this machine, or the repository it
    /// copies, a member of its Projet.
    fn found(&self, place: Workplace, project: Option<&Project>) -> Result<Found, HostedRefusal> {
        let (repository, branch) = match place {
            Workplace::Empty => return Ok(Found::Empty),
            Workplace::InPlace(FolderLookup::Home) => {
                let home = self.options.home_root.clone().filter(|h| h.is_dir());
                return home
                    .map(Found::Folder)
                    .ok_or_else(|| HostedRefusal::new(500, "the daemon has no home folder"));
            }
            Workplace::InPlace(FolderLookup::Path(path)) => return folder(path),
            Workplace::InPlace(FolderLookup::ProjectRepo(_)) => {
                return folder(primary_of(project)?.into())
            }
            Workplace::Copy { repository, branch } => match repository {
                None => (primary_of(project)?, branch),
                Some(repository) => {
                    let project = project.ok_or_else(no_project)?;
                    if !holds(project, &repository) {
                        return Err(bad(format!(
                            "repository `{repository}` is not a member of project `{}`",
                            project.name
                        )));
                    }
                    (repository, branch)
                }
            },
        };
        Ok(Found::Copy { repository, branch })
    }
}

/// `open`, its folder chosen: when it names none, the repository of its
/// Projet, else the home folder.
fn chosen(open: &OpenSession, project: Option<&Project>) -> OpenSession {
    let mut open = open.clone();
    if open.folder == HostedFolder::Unset {
        open.folder = match project.and_then(Project::default_primary) {
            Some(_) => HostedFolder::ProjectRepo,
            None => HostedFolder::Home,
        };
    }
    open
}

/// Where a session works, found.
enum Found {
    Folder(PathBuf),
    Copy {
        repository: String,
        branch: Option<String>,
    },
    Empty,
}

/// The folder `path` of this machine, when there is one.
fn folder(path: PathBuf) -> Result<Found, HostedRefusal> {
    match path.is_dir() {
        true => Ok(Found::Folder(path)),
        false => Err(bad(format!("there is no folder {}", path.display()))),
    }
}

fn no_project() -> HostedRefusal {
    bad("a repository of a project was asked for, in a project that does not exist")
}

/// The primary repository of `project`.
fn primary_of(project: Option<&Project>) -> Result<String, HostedRefusal> {
    let project = project.ok_or_else(no_project)?;
    let primary = project.default_primary().ok_or_else(|| {
        bad(format!(
            "project `{}` has no repository: add one to it",
            project.name
        ))
    })?;
    Ok(primary.to_string())
}
