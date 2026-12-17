//! Mount a directory as a live page, or the port of an app served at its own
//! origin (`pdo page mount`, `POST /pages`), with an optional reading guide
//! checked before anything is stored.

use std::path::PathBuf;
use std::sync::Arc;

use pdo_kernel::authorization::{authorize, Denied};
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::sent_files::{self, SentFile};
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};

use super::page_journal::{journal, PageMountLock, SessionClaim};
use super::place_page_mount::PlacePageMount;
use super::ports::{InsertError, PageFiles, PageMountRepository, Runs, StorageError};
use super::record_audit::RecordAudit;
use crate::domain::audit::ActorHint;
use crate::domain::page_guide::{self, GuideEntry, GuideLink};
use crate::domain::page_mount::{
    check_mountable, validate_name, validate_port, validate_port_name, MountError, PageMount,
    PageSource,
};

/// What a mount is asked to serve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MountTarget {
    /// A directory, as the caller names it.
    Directory(PathBuf),
    /// The port an app listens on, in loopback of the caller's machine.
    Port(u16),
}

pub struct MountPageCommand {
    pub name: String,
    pub target: MountTarget,
    /// The guide file's text, as written (YAML or JSON), if the page has one.
    pub guide: Option<String>,
    /// The origin the caller declared, for the audit row.
    pub hint: ActorHint,
    /// The Projet the page goes in, when the caller names one; an agent's
    /// page is always in the Projet of its Run.
    pub project_id: Option<String>,
    /// The page's files, sent by a caller whose disk the daemon does not
    /// share: kept on the daemon's side and mounted there, in place of
    /// `directory` (theirs).
    pub files: Option<Vec<SentFile>>,
}

/// Why the page was not mounted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MountPageError {
    Refused(Denied),
    /// The agent's session claim does not name a live node session.
    SessionRefused(String),
    Invalid(MountError),
    Storage(StorageError),
    /// The Run's event log refused the journal line; the mount was rolled back.
    Journal(String),
}

pub struct MountPage {
    pages: Arc<dyn PageMountRepository>,
    files: Arc<dyn PageFiles>,
    runs: Arc<dyn Runs>,
    audit: RecordAudit,
    host: Arc<dyn ExtensionHost>,
    lock: PageMountLock,
    place: Arc<PlacePageMount>,
}

impl MountPage {
    pub fn new(
        pages: Arc<dyn PageMountRepository>,
        files: Arc<dyn PageFiles>,
        runs: Arc<dyn Runs>,
        audit: RecordAudit,
        host: Arc<dyn ExtensionHost>,
        lock: PageMountLock,
        place: Arc<PlacePageMount>,
    ) -> Self {
        Self {
            pages,
            files,
            runs,
            audit,
            host,
            lock,
            place,
        }
    }

    /// Mount for `actor`. An agent's mount belongs to its Run (archived with
    /// it), is in the Projet of that Run, owned by the one who created it, and
    /// journaled in its log; anyone else's is theirs, in the Projet they name
    /// (none by default), and audited. The mount is judged in its Projet.
    pub async fn execute(
        &self,
        actor: &Actor,
        mut command: MountPageCommand,
    ) -> Result<PageMount, MountPageError> {
        let session = SessionClaim::of(actor);
        let (owner, project_id) = match &session {
            Some(claim) => {
                let project = self.place.project_of_run(&claim.run_id).await;
                if command.project_id.is_some() && command.project_id != project {
                    return Err(MountPageError::Invalid(MountError::Invalid(
                        "a node mounts its pages in the Projet of its Run".to_string(),
                    )));
                }
                (self.runs.creator_of_run(&claim.run_id).await, project)
            }
            None => (Some(actor.clone()), command.project_id.clone()),
        };
        let operation =
            Operation::new(ResourceKind::PageMount, Verb::Create).in_projects(project_id.clone());
        authorize(self.host.as_ref(), actor, &operation).map_err(MountPageError::Refused)?;
        let _guard = self.lock.lock().await;
        if let Some(claim) = &session {
            self.runs
                .verify(&claim.run_id, &claim.node_id)
                .await
                .map_err(MountPageError::SessionRefused)?;
        }

        let directory = match &command.target {
            MountTarget::Directory(directory) => directory.clone(),
            // A mount de port: the app is the caller's, no file to keep.
            MountTarget::Port(port) => {
                let port = *port;
                validate_port_name(&command.name).map_err(MountPageError::Invalid)?;
                validate_port(port).map_err(MountPageError::Invalid)?;
                if command.files.is_some() {
                    return Err(MountPageError::Invalid(MountError::Invalid(
                        "a port mount serves an app, not files: send no files with it".to_string(),
                    )));
                }
                // The proxy reaches the daemon's loopback only: a port of a
                // Runner's machine is not reachable from here yet.
                let runner = session
                    .as_ref()
                    .and_then(|claim| self.runs.provided_runner_of(&claim.run_id));
                if let Some(runner) = runner {
                    return Err(MountPageError::Invalid(MountError::Invalid(format!(
                        "a port mount is served from the daemon's machine only: this Run runs \
                         on Runner `{runner}`, whose ports PDO cannot reach yet"
                    ))));
                }
                let source = PageSource::Port { port };
                return self
                    .mount(command, source, session, owner, project_id)
                    .await;
            }
        };
        validate_name(&command.name).map_err(MountPageError::Invalid)?;
        let sent = match command.files.take() {
            Some(files) => {
                let total = sent_files::total(&files);
                if total > sent_files::MAX_SENT_BYTES {
                    let what = format!("the page `{}`", command.name);
                    return Err(MountPageError::Invalid(MountError::Invalid(
                        sent_files::too_large(&what, total),
                    )));
                }
                // Up to 50 MB written to the disk: off the runtime's workers.
                let (store, name) = (self.files.clone(), command.name.clone());
                let stored = tokio::task::spawn_blocking(move || store.store_sent(&name, &files))
                    .await
                    .map_err(|e| {
                        MountPageError::Invalid(MountError::Invalid(format!(
                            "cannot keep the page sent: {e}"
                        )))
                    })?;
                Some(stored.map_err(MountPageError::Invalid)?)
            }
            None => None,
        };
        let mounted = match self.directory_of(sent.as_deref().unwrap_or(&directory)) {
            Ok(source) => {
                self.mount(command, source, session, owner, project_id)
                    .await
            }
            Err(error) => Err(error),
        };
        if let (Err(_), Some(sent)) = (&mounted, &sent) {
            self.files.discard_sent(sent);
        }
        mounted
    }

    /// The directory `asked` canonical, once it may be mounted.
    fn directory_of(&self, asked: &std::path::Path) -> Result<PageSource, MountPageError> {
        let directory = self
            .files
            .canonical_directory(asked)
            .map_err(MountPageError::Invalid)?;
        check_mountable(&directory).map_err(MountPageError::Invalid)?;
        Ok(PageSource::Directory {
            directory: directory.to_string_lossy().into_owned(),
        })
    }

    /// The mount of `command`, serving `source`.
    async fn mount(
        &self,
        command: MountPageCommand,
        source: PageSource,
        session: Option<SessionClaim>,
        owner: Option<Actor>,
        project_id: Option<String>,
    ) -> Result<PageMount, MountPageError> {
        let guide = match &command.guide {
            Some(raw) => Some(
                self.checked_guide(raw, &source)
                    .await
                    .map_err(|why| MountPageError::Invalid(MountError::Invalid(why)))?,
            ),
            None => None,
        };
        let mount = PageMount {
            name: command.name.clone(),
            source,
            run_id: session.as_ref().map(|claim| claim.run_id.clone()),
            node_id: session.as_ref().map(|claim| claim.node_id.clone()),
            created_at: pdo_kernel::clock::now_iso(),
            guide,
            owner,
            project_id,
        };
        match self.pages.insert(&mount).await {
            Ok(()) => {}
            Err(InsertError::Duplicate) => {
                return Err(MountPageError::Invalid(MountError::Duplicate(command.name)))
            }
            Err(InsertError::Storage(e)) => return Err(MountPageError::Storage(e)),
        }

        if let Err(error) = journal(
            &self.runs,
            &self.audit,
            session.as_ref(),
            command.hint,
            "page_mount.mounted",
            None,
            Some(serde_json::json!(mount)),
        )
        .await
        {
            if let Err(rollback) = self.pages.remove(&mount.name).await {
                tracing::error!(
                    "failed to roll back page mount {} after event error: {rollback}",
                    mount.name
                );
            }
            return Err(MountPageError::Journal(error));
        }
        Ok(mount)
    }

    /// The guide's entries, once its format is right and every link leads
    /// somewhere: a Run and node that exist, a file beneath a mounted
    /// directory. A path of a mount de port is the app's (relative or from its
    /// root, `/login`): never checked.
    async fn checked_guide(
        &self,
        raw: &str,
        source: &PageSource,
    ) -> Result<Vec<GuideEntry>, String> {
        let entries = page_guide::parse(raw)?;
        for (index, (entry, link)) in entries.iter().enumerate() {
            let at = |why: String| format!("guide entry {}: {why}", index + 1);
            let (run_id, node_id) = match link {
                GuideLink::Run { run_id } | GuideLink::Review { run_id } => (run_id, None),
                GuideLink::Node { run_id, node_id }
                | GuideLink::Artifact {
                    run_id, node_id, ..
                } => (run_id, Some(node_id)),
                GuideLink::Path(components) => {
                    let PageSource::Directory { directory } = source else {
                        continue;
                    };
                    let directory = std::path::Path::new(directory);
                    if !self.files.exists(directory, components).await {
                        return Err(at(format!("`{}` is not a file of the page", entry.link)));
                    }
                    continue;
                }
                GuideLink::AppPath => {
                    if matches!(source, PageSource::Directory { .. }) {
                        let relative = entry.link.trim_start_matches('/');
                        let example = if relative.is_empty() {
                            "index.html"
                        } else {
                            relative
                        };
                        return Err(at(format!(
                            "link `{}` leads nowhere: a path of a mounted directory is relative \
                             (`{example}`)",
                            entry.link
                        )));
                    }
                    continue;
                }
                GuideLink::Extension | GuideLink::Anchor => continue,
            };
            let Some(nodes) = self.runs.node_ids(run_id).await else {
                return Err(at(format!("Run `{run_id}` not found")));
            };
            if let Some(node_id) = node_id {
                if !nodes.iter().any(|n| n == node_id) {
                    return Err(at(format!("node `{node_id}` not found in Run `{run_id}`")));
                }
            }
        }
        Ok(entries.into_iter().map(|(entry, _)| entry).collect())
    }
}
