//! The supervisor of the installed extensions (`ExtensionSupervisor`): it
//! installs an extension from a file, starts it in its own process over a
//! private channel, registers it in the live registry, restarts it on
//! request, removes it, and starts again at boot the ones the previous run
//! left. The gestures are in `gestures.rs`, the talks with a process in
//! `wire.rs`.
//!
//! Gestures that run an executable are slow and fallible, so the entries sit
//! behind a plain mutex that is never held across an `await`: a gesture reads
//! or changes an entry, releases the lock, then talks to the process.

use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, OnceLock};

use pdo_extension_api::channel::Handshake;
use pdo_kernel::extension_host::{ExtensionHost, Extensions};
use tokio::sync::oneshot;

use super::channel::{Process, SocketDir};
use super::host_endpoint::HostEndpoint;
use super::refusal::Refusal;
use super::skill_bank::SkillBank;
use super::store::{Origin, Record, Store};
use super::view::{ExtensionKind, ExtensionState, ExtensionView};

/// The names an installed extension may not take: `pdo ext <word>` is a
/// gesture of the instance before it is the command line of an extension.
pub(super) const RESERVED_IDS: &[&str] = &["install", "list", "remove", "restart"];

/// What the relay needs to reach a running extension.
#[derive(Clone)]
pub(crate) struct Target {
    pub socket: PathBuf,
    pub secret: String,
}

/// What the relay finds for an id.
pub(crate) enum Lookup {
    /// No installed extension has this id.
    Absent,
    /// Installed, but its process is not there to answer.
    Down(String),
    Ready(Target),
}

/// One installed extension the supervisor knows, running or not.
pub(super) struct Entry {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) version: String,
    pub(super) origin: Origin,
    pub(super) state: ExtensionState,
    pub(super) detail: Option<String>,
    /// Where its process listens; `None` while it has none.
    pub(super) link: Option<Target>,
    /// The id of its process, while it runs.
    pub(super) pid: Option<u32>,
    /// Asks the task that owns the process to stop it, and tells when done.
    pub(super) stop: Option<oneshot::Sender<oneshot::Sender<()>>>,
    pub(super) record: Option<Record>,
}

pub(super) struct Paths {
    pub(super) store: Store,
    pub(super) data_root: PathBuf,
}

/// Installs, supervises and removes the extensions that run in their own
/// process.
pub struct ExtensionSupervisor {
    pub(super) extensions: Extensions,
    entries: Mutex<Vec<Entry>>,
    paths: OnceLock<Paths>,
    sockets: OnceLock<SocketDir>,
    pub(super) host: HostEndpoint,
    pub(super) next_socket: AtomicU64,
    /// Where the skills of an installed extension go, once the daemon wired
    /// its contexts.
    skills: OnceLock<Arc<dyn SkillBank>>,
}

/// What a started process told the daemon.
pub(super) struct Launched {
    pub(super) process: Process,
    pub(super) target: Target,
    pub(super) handshake: Handshake,
}

impl ExtensionSupervisor {
    pub fn new(extensions: Extensions) -> Self {
        let host = HostEndpoint::new(extensions.clone());
        Self {
            extensions,
            entries: Mutex::default(),
            paths: OnceLock::new(),
            sockets: OnceLock::new(),
            host,
            next_socket: AtomicU64::new(0),
            skills: OnceLock::new(),
        }
    }

    /// Plug in the Banque de skills the skills of an installed extension are
    /// seeded into when it starts, and withdrawn from when it is removed.
    pub fn serve_skills(&self, bank: Arc<dyn SkillBank>) {
        if self.skills.set(bank).is_err() {
            tracing::warn!("the skill bank was plugged twice; the second is ignored");
        }
    }

    /// Seed the skills `extension` brings, like a compiled extension's at the
    /// daemon's start: the ones it no longer brings leave the bank. In the
    /// background: a node never waits for it to start.
    pub(super) fn offer_skills(&self, extension: &str) {
        let Some(bank) = self.skills.get().cloned() else {
            return;
        };
        let provided = self
            .extensions
            .skills()
            .into_iter()
            .find(|provided| provided.manifest.id == extension);
        if let Some(provided) = provided {
            tokio::spawn(async move { bank.seed(provided).await });
        }
    }

    /// Take the skills `extension` brought out of the bank.
    pub(super) async fn withdraw_skills(&self, extension: &str) {
        if let Some(bank) = self.skills.get() {
            bank.withdraw(extension).await;
        }
    }

    /// Know where the daemon keeps its files, and start again the extensions
    /// the previous run installed, in the background: the daemon does not wait
    /// for them. Their entries show `starting` until each answered. Must be
    /// called from within the daemon's tokio runtime.
    pub fn boot(self: &Arc<Self>, data_root: PathBuf, bin_root: PathBuf) {
        let store = Store::new(bin_root);
        let records = store.load();
        if self.paths.set(Paths { store, data_root }).is_err() {
            tracing::warn!(
                "the extension supervisor was started twice; the second start is ignored"
            );
            return;
        }
        {
            let mut entries = self.entries();
            for record in &records {
                entries.push(Entry {
                    id: record.id.clone(),
                    name: record.name.clone(),
                    version: record.version.clone(),
                    origin: record.origin.clone(),
                    state: ExtensionState::Starting,
                    detail: None,
                    link: None,
                    pid: None,
                    stop: None,
                    record: Some(record.clone()),
                });
            }
        }
        if records.is_empty() {
            return;
        }
        let supervisor = self.clone();
        tokio::spawn(async move {
            for record in records {
                supervisor.revive(record).await;
            }
        });
    }

    pub(super) fn entries(&self) -> std::sync::MutexGuard<'_, Vec<Entry>> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn paths(&self) -> Result<&Paths, Refusal> {
        self.paths.get().ok_or(Refusal::Unavailable)
    }

    pub(super) fn sockets(&self) -> Result<&SocketDir, Refusal> {
        if let Some(sockets) = self.sockets.get() {
            return Ok(sockets);
        }
        let dir = SocketDir::create()
            .map_err(|e| Refusal::Disk(format!("cannot create the channel folder: {e}")))?;
        let (listener, _) = dir
            .bind("host")
            .map_err(|e| Refusal::Disk(format!("cannot create the host socket: {e}")))?;
        self.host
            .serve(listener)
            .map_err(|e| Refusal::Disk(format!("cannot serve the host socket: {e}")))?;
        // Two gestures racing: the first folder wins, the other is removed.
        let _ = self.sockets.set(dir);
        self.sockets.get().ok_or(Refusal::Unavailable)
    }

    /// Every extension of the instance: the installed ones the supervisor
    /// knows (failed or starting included), then the compiled ones, in
    /// registration order.
    pub fn list(&self) -> Vec<ExtensionView> {
        let entries = self.entries();
        let mut views: Vec<ExtensionView> = self
            .extensions
            .iter()
            .filter(|(manifest, _)| !entries.iter().any(|e| e.id == manifest.id))
            .map(|(manifest, _)| ExtensionView {
                id: manifest.id,
                name: manifest.name,
                version: manifest.version,
                kind: ExtensionKind::Compiled,
                state: ExtensionState::Running,
                detail: None,
                source: "PDO".to_string(),
                pid: None,
            })
            .collect();
        views.extend(entries.iter().map(Entry::view));
        views
    }

    /// What the relay of `/ext/<id>/…` finds.
    pub(crate) fn lookup(&self, id: &str) -> Lookup {
        match self.entries().iter().find(|e| e.id == id) {
            None => Lookup::Absent,
            Some(entry) => match (&entry.state, &entry.link) {
                (ExtensionState::Running, Some(target)) => Lookup::Ready(target.clone()),
                (ExtensionState::Failed, _) => Lookup::Down(
                    entry
                        .detail
                        .clone()
                        .unwrap_or_else(|| "it failed".to_string()),
                ),
                _ => Lookup::Down("it is starting".to_string()),
            },
        }
    }

    // ---- the pieces ----------------------------------------------------

    pub(super) fn drop_entry(&self, id: &str) {
        self.entries().retain(|e| e.id != id);
    }

    /// The process runs and its extension is registered: record it, name it
    /// at the host endpoint, watch it.
    pub(super) fn finish(self: &Arc<Self>, id: &str, launched: Launched, record: Option<Record>) {
        let Launched {
            mut process,
            target,
            handshake,
        } = launched;
        self.host.name(&target.secret, id);
        let pid = process.pid();
        let (stop_tx, stop_rx) = oneshot::channel::<oneshot::Sender<()>>();
        {
            let mut entries = self.entries();
            if let Some(entry) = entries.iter_mut().find(|e| e.id == id) {
                entry.name = handshake.manifest.name.clone();
                entry.version = handshake.manifest.version.clone();
                entry.state = ExtensionState::Running;
                entry.detail = None;
                entry.link = Some(target.clone());
                entry.pid = pid;
                entry.stop = Some(stop_tx);
                if record.is_some() {
                    entry.record = record;
                }
            }
        }
        self.offer_skills(id);
        self.extensions.announce_changed();
        let supervisor = self.clone();
        let id = id.to_string();
        tokio::spawn(async move {
            tokio::select! {
                status = process.wait() => {
                    let why = match status {
                        Ok(status) => format!("the process exited ({status})"),
                        Err(e) => format!("the process cannot be watched: {e}"),
                    };
                    tracing::error!("installed extension `{id}`: {why}");
                    supervisor.host.forget(&target.secret);
                    supervisor.fail(&id, why);
                }
                done = stop_rx => {
                    process.stop().await;
                    supervisor.host.forget(&target.secret);
                    let _ = std::fs::remove_file(&target.socket);
                    if let Ok(done) = done {
                        let _ = done.send(());
                    }
                }
            }
        });
    }

    /// Mark `id` failed, with the reason, and tell the interface.
    pub(super) fn fail(&self, id: &str, why: String) {
        {
            let mut entries = self.entries();
            if let Some(entry) = entries.iter_mut().find(|e| e.id == id) {
                entry.state = ExtensionState::Failed;
                entry.detail = Some(why);
                entry.link = None;
                entry.pid = None;
                entry.stop = None;
            }
        }
        self.extensions.announce_changed();
    }

    pub(super) fn failed(&self, id: &str, refusal: Refusal) -> Result<ExtensionView, Refusal> {
        self.fail(id, refusal.to_string());
        Err(refusal)
    }

    pub(super) fn view(&self, id: &str) -> Option<ExtensionView> {
        self.entries().iter().find(|e| e.id == id).map(Entry::view)
    }

    pub(super) fn unknown(&self, id: &str) -> Refusal {
        if self.extensions.contains(id) {
            Refusal::Compiled(id.to_string())
        } else {
            Refusal::UnknownId(id.to_string())
        }
    }
}

impl Entry {
    pub(super) fn view(&self) -> ExtensionView {
        ExtensionView {
            id: self.id.clone(),
            name: self.name.clone(),
            version: self.version.clone(),
            kind: ExtensionKind::Installed,
            state: self.state,
            detail: self.detail.clone(),
            source: match &self.origin {
                Origin::File { .. } => "From a file".to_string(),
            },
            pid: self.pid,
        }
    }
}
