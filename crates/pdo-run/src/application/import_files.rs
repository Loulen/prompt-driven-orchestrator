//! `ImportFiles`: files from the user's machine given to a node that holds a
//! live session (« Fichier importé en cours de Run »). They land in the Run's
//! Blackboard under `.pdo/artifacts/_attachments/<node-id>/` of its worktree:
//! never committed, removed with the Run. When the session runs on a provided
//! Runner, they are sent there too, and imported only once it took them. The
//! agent is not told; the UI hands the user a text to send it.

use std::io::Write;
use std::path::{Path, PathBuf};

use pdo_kernel::authorization::Denied;
use pdo_kernel::Actor;
use pdo_runner::domain::seed_batches::MAX_SHIPPED_BYTES;
use pdo_session::domain::declared_wait::{live_target, WaitRefusal};
use pdo_session::domain::names::node_session_name;
use pdo_workspace::domain::worktree_layout::RUN_ARTIFACTS_RELATIVE;
use tracing::warn;

use crate::application::events::load_events;
use crate::application::operations::on_node;
use crate::domain::blackboard::{node_attachments_dir, suffixed_name};
use crate::domain::live_session::wait_facts;
use crate::domain::projection::project;
use crate::Runs;

/// One file of an import, its name already checked.
pub struct ImportFile {
    pub name: String,
    pub data: Vec<u8>,
}

/// One file once written: its final name (suffixed when the name was taken)
/// and its path relative to the Run's worktree root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedFile {
    pub name: String,
    pub path: String,
    pub size: u64,
}

/// Where an import goes, once every precondition held: the node's live
/// iteration, and the worktree its files land in.
#[derive(Debug, Clone)]
pub struct ImportTarget {
    pub iter: i64,
    run_id: String,
    worktree: PathBuf,
    relative_dir: PathBuf,
    /// The provided Runner the session runs on, as people read it; `None` on
    /// the embedded Runner, which works in `worktree` itself.
    runner: Option<String>,
}

/// What one import put in the worktree, to take back if it fails.
#[derive(Debug, Default)]
struct Written {
    files: Vec<ImportedFile>,
    /// The node's folder was not there before.
    folder: bool,
    /// Nor the `.gitignore` of the attachments.
    gitignore: bool,
}

/// Why nothing was imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    Refused(Denied),
    /// The node holds no session that could receive the files: why, and the
    /// iteration asked about.
    Session(WaitRefusal, i64),
    /// The Run's worktree is not on disk.
    WorktreeMissing,
    /// The Run's log could not be read.
    Storage(String),
    /// `file` is over what the link to the provided Runner `runner` carries
    /// ([`MAX_SHIPPED_BYTES`]).
    FileTooLargeForRunner {
        file: String,
        runner: String,
    },
    /// The daemon could not write the files into its worktree.
    WriteFailed(String),
    /// The provided Runner `runner` did not take the files: unreachable,
    /// silent, or refusing them.
    RunnerDidNotTake {
        runner: String,
        cause: String,
    },
}

impl Runs {
    /// The first step of an import, before its body is read: the Autorisation
    /// d'opération (`Node × import_files`), then the node's live session (the
    /// projection, then tmux), then the Run's worktree.
    pub async fn import_target(
        &self,
        actor: &Actor,
        run_id: &str,
        node_id: &str,
        iter: Option<i64>,
    ) -> Result<ImportTarget, ImportError> {
        self.authorize(actor, &on_node("import_files", run_id, node_id))
            .await
            .map_err(ImportError::Refused)?;
        let events = load_events(self, run_id)
            .await
            .map_err(|e| ImportError::Storage(e.to_string()))?;
        let run = project(&events);
        let facts = run.as_ref().map(|run| wait_facts(run, node_id));
        let iter = live_target(facts.as_ref(), iter)
            .map_err(|(refusal, iter)| ImportError::Session(refusal, iter))?;
        if !self
            .runner()
            .session_alive(&node_session_name(run_id, node_id, iter))
        {
            return Err(ImportError::Session(WaitRefusal::NodeSessionNotLive, iter));
        }
        let Some(run) = run else {
            return Err(ImportError::Session(WaitRefusal::RunNotFound, iter));
        };
        let worktree = crate::application::paths::run_worktree(self, &run);
        if !worktree.is_dir() {
            return Err(ImportError::WorktreeMissing);
        }
        let runners = self.runners();
        Ok(ImportTarget {
            iter,
            run_id: run_id.to_string(),
            worktree,
            relative_dir: node_attachments_dir(Path::new(RUN_ARTIFACTS_RELATIVE), node_id),
            runner: runners.runner_of(run_id).map(|id| runners.name_of(&id)),
        })
    }

    /// The second step: `files` where the node's session reads them. All or
    /// nothing on the daemon: a file the provided Runner cannot receive is
    /// refused before anything is written, and what was written is taken back
    /// when that Runner does not take it all. Ends even if the caller stops
    /// waiting, so that no import stays half-done.
    pub async fn import_files(
        &self,
        target: &ImportTarget,
        files: Vec<ImportFile>,
    ) -> Result<Vec<ImportedFile>, ImportError> {
        if let Some(runner) = &target.runner {
            if let Some(file) = files
                .iter()
                .find(|file| file.data.len() as u64 > MAX_SHIPPED_BYTES)
            {
                return Err(ImportError::FileTooLargeForRunner {
                    file: file.name.clone(),
                    runner: runner.clone(),
                });
            }
        }
        let port = self.runner_link().runner().clone();
        let target = target.clone();
        tokio::task::spawn_blocking(move || {
            let written = target.write(&files).map_err(|e| {
                ImportError::WriteFailed(format!(
                    "failed to write into {}: {e}",
                    target.relative_dir().display()
                ))
            })?;
            if let Some(runner) = &target.runner {
                if let Err(e) = port.send_files(&target.run_id, &target.to_send(&written)) {
                    warn!(
                        "run {}: import not taken by the Runner `{runner}`: {e:#}",
                        target.run_id
                    );
                    target.take_back(&written);
                    return Err(ImportError::RunnerDidNotTake {
                        runner: runner.clone(),
                        cause: e.root_cause().to_string(),
                    });
                }
            }
            Ok(written.files)
        })
        .await
        .map_err(|e| ImportError::WriteFailed(format!("the import crashed: {e}")))?
    }
}

impl ImportTarget {
    /// The folder the files land in, relative to the worktree root.
    pub fn relative_dir(&self) -> &Path {
        &self.relative_dir
    }

    /// The `.gitignore` of the attachments, relative to the worktree root.
    fn gitignore(&self) -> PathBuf {
        self.relative_dir.with_file_name(".gitignore")
    }

    /// Write every file, in order. A name already present (on disk, or earlier
    /// in the same import) is never overwritten: the file takes the first free
    /// `-1`, `-2`… suffix. All or nothing: on a write error, what this call
    /// wrote is removed before the error is returned.
    fn write(&self, files: &[ImportFile]) -> std::io::Result<Written> {
        let dir = self.worktree.join(&self.relative_dir);
        let mut written = Written {
            folder: !dir.exists(),
            ..Written::default()
        };
        std::fs::create_dir_all(&dir)?;
        let result = files
            .iter()
            .try_for_each(|file| self.write_one(&dir, file, &mut written.files));
        if let Err(e) = result {
            self.take_back(&written);
            return Err(e);
        }
        // Out of `git status` whatever the repository ignores: the Blackboard
        // is never committed anyway (the delivery leaves the artifacts out).
        let ignore = self.worktree.join(self.gitignore());
        if !ignore.exists() {
            written.gitignore = std::fs::write(ignore, "*\n").is_ok();
        }
        Ok(written)
    }

    /// What the Runner must receive of `written`: the `.gitignore` first, so
    /// that git never sees a file there without it.
    fn to_send(&self, written: &Written) -> Vec<PathBuf> {
        std::iter::once(self.gitignore())
            .chain(written.files.iter().map(|file| PathBuf::from(&file.path)))
            .collect()
    }

    /// Remove what an import wrote. Only empty folders go: another import's
    /// files, of this node or of another, stay with their `.gitignore`.
    fn take_back(&self, written: &Written) {
        for file in &written.files {
            let _ = std::fs::remove_file(self.worktree.join(&file.path));
        }
        let dir = self.worktree.join(&self.relative_dir);
        if !written.folder || std::fs::remove_dir(&dir).is_err() {
            return;
        }
        let Some(attachments) = dir.parent() else {
            return;
        };
        let alone = std::fs::read_dir(attachments).is_ok_and(|entries| entries.count() == 1);
        if written.gitignore && alone {
            let _ = std::fs::remove_file(self.worktree.join(self.gitignore()));
        }
        let _ = std::fs::remove_dir(attachments);
    }

    fn write_one(
        &self,
        dir: &Path,
        file: &ImportFile,
        written: &mut Vec<ImportedFile>,
    ) -> std::io::Result<()> {
        let mut n = 0;
        loop {
            let name = if n == 0 {
                file.name.clone()
            } else {
                suffixed_name(&file.name, n)
            };
            // `create_new` makes the "free name" check and the claim one step:
            // a concurrent import never overwrites this one.
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dir.join(&name))
            {
                Ok(mut handle) => {
                    written.push(ImportedFile {
                        path: self.relative_dir.join(&name).to_string_lossy().into_owned(),
                        name,
                        size: file.data.len() as u64,
                    });
                    return handle.write_all(&file.data);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
                // A concurrent import that failed took the empty folder back
                // between our creation and this file: make it again.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && !dir.exists() => {
                    std::fs::create_dir_all(dir)?
                }
                Err(e) => return Err(e),
            }
        }
    }
}
