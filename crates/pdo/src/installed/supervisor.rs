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

use pdo_extension_api::channel::{Handshake, HookSet};
use pdo_kernel::extension_host::{ExtensionHost, Extensions};
use tokio::sync::oneshot;

use super::channel::{Process, SocketDir};
use super::host_endpoint::HostEndpoint;
use super::proxy::RemoteExtension;
use super::refusal::Refusal;
use super::restart::{RestartPolicy, Running};
use super::skill_bank::SkillBank;
use super::store::{Record, Store};
use super::view::{ExtensionState, ExtensionView};

use super::entry::compiled_view;
pub(super) use super::entry::Entry;

/// The names an installed extension may not take: `pdo ext <word>` is a
/// gesture of the instance before it is the command line of an extension.
pub(super) const RESERVED_IDS: &[&str] = &[
    "contract",
    "install",
    "list",
    "remove",
    "restart",
    "source",
    "available",
    "update",
    "purge",
];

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
    pub(super) policy: RestartPolicy,
    /// Where the skills of an installed extension go, once the daemon wired
    /// its contexts.
    skills: OnceLock<Arc<dyn SkillBank>>,
    /// One change of version at a time.
    pub(super) swaps: tokio::sync::Mutex<()>,
    /// The product's name, as the Marque says it (`powers.rs`).
    pub(super) product: &'static str,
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
            policy: RestartPolicy::from_env(),
            skills: OnceLock::new(),
            product: crate::Brand::default().name(),
            swaps: tokio::sync::Mutex::new(()),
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
        let kept = store.clone();
        if self.paths.set(Paths { store, data_root }).is_err() {
            tracing::warn!(
                "the extension supervisor was started twice; the second start is ignored"
            );
            return;
        }
        // Before any Run is placed.
        self.host.floors.restore(&kept, &records);
        {
            let mut entries = self.entries();
            for record in &records {
                let entry = Entry::new(
                    &record.id,
                    &record.name,
                    &record.version,
                    record.origin.clone(),
                    Some(record.clone()),
                );
                // Registered at once, from what its last handshake declared:
                // until its process answers, its `authorize` refuses, so a
                // restart of the daemon never opens a gap in what it vetoes.
                if let Some(handshake) = &record.handshake {
                    if self.extensions.contains(&record.id) {
                        tracing::error!(
                            "installed extension `{}` shares its id with a compiled one: not registered",
                            record.id
                        );
                    } else if let Err(e) = self.extensions.add(Box::new(RemoteExtension::new(
                        handshake,
                        entry.hooks.clone(),
                    ))) {
                        tracing::error!(
                            "installed extension `{}` is not registered: {e}",
                            record.id
                        );
                    } else {
                        entry.hooks.set_registered(true);
                    }
                }
                entries.push(entry);
            }
        }
        if records.is_empty() {
            return;
        }
        let supervisor = self.clone();
        // What must reach them waits for their first start (CORE-776).
        let starting = self.extensions.starting();
        tokio::spawn(async move {
            for record in records {
                supervisor.revive(record).await;
            }
            drop(starting);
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
            .map(|(manifest, extension)| compiled_view(manifest, extension.as_ref(), self.product))
            .collect();
        views.extend(entries.iter().map(|entry| {
            let mut view = entry.view(self.product);
            view.data_dir = self
                .paths()
                .ok()
                .map(|paths| paths.data_root.join(&entry.id).display().to_string());
            view
        }));
        views
    }

    /// What the relay of `/ext/<id>/…` finds.
    pub(crate) fn lookup(&self, id: &str) -> Lookup {
        match self.entries().iter().find(|e| e.id == id) {
            None => Lookup::Absent,
            Some(entry) => match (&entry.state, &entry.target) {
                (ExtensionState::Running, Some(target)) => Lookup::Ready(target.clone()),
                (ExtensionState::Failed, _) => Lookup::Down(
                    entry
                        .detail
                        .clone()
                        .unwrap_or_else(|| "it failed".to_string()),
                ),
                (ExtensionState::Restarting, _) => {
                    Lookup::Down("it crashed and is being restarted".to_string())
                }
                _ => Lookup::Down("it is starting".to_string()),
            },
        }
    }

    // ---- the pieces ----------------------------------------------------

    pub(super) fn drop_entry(&self, id: &str) {
        self.entries().retain(|e| e.id != id);
    }

    /// The process runs and its extension is registered: record it, and hand
    /// it to the task that watches it.
    pub(super) fn finish(self: &Arc<Self>, id: &str, launched: Launched, record: Option<Record>) {
        let Launched {
            process,
            target,
            handshake,
        } = launched;
        let Some((stop_rx, generation)) =
            self.activate_new(id, &target, &handshake, process.pid(), record)
        else {
            return;
        };
        tokio::spawn(self.clone().supervise(
            id.to_string(),
            Some(Running {
                process,
                target,
                stop_rx,
            }),
            String::new(),
            generation,
        ));
    }

    fn activate_new(
        &self,
        id: &str,
        target: &Target,
        handshake: &Handshake,
        pid: Option<u32>,
        record: Option<Record>,
    ) -> Option<(oneshot::Receiver<oneshot::Sender<()>>, u64)> {
        let generation = self.entries().iter().find(|e| e.id == id)?.generation;
        let stop = self.activate(id, target, handshake, pid, record, Some(generation))?;
        Some((stop, generation))
    }

    /// Mark `id` running on `target`: show it, point its hooks at it. `None` when the entry is gone or a
    /// gesture took it over since `generation` (the caller discards the process).
    pub(super) fn activate(
        &self,
        id: &str,
        target: &Target,
        handshake: &Handshake,
        pid: Option<u32>,
        record: Option<Record>,
        generation: Option<u64>,
    ) -> Option<oneshot::Receiver<oneshot::Sender<()>>> {
        let (stop_tx, stop_rx) = oneshot::channel::<oneshot::Sender<()>>();
        {
            let mut entries = self.entries();
            let entry = entries
                .iter_mut()
                .find(|e| e.id == id && generation.is_none_or(|g| e.generation == g))?;
            entry.name = handshake.manifest.name.clone();
            entry.version = handshake.manifest.version.clone();
            entry.state = ExtensionState::Running;
            entry.detail = None;
            entry.target = Some(target.clone());
            entry.pid = pid;
            entry.stop = Some(stop_tx);
            entry.crashes = None;
            entry.next_try_at = None;
            if record.is_some() {
                entry.record = record;
            }
            entry
                .hooks
                .up(target.clone(), handshake.hooks.clone().map(HookSet::of));
        }
        self.offer_skills(id);
        self.extensions.announce_changed();
        Some(stop_rx)
    }

    /// Mark `id` failed, with the reason, and tell the interface.
    pub(super) fn fail(&self, id: &str, why: String) {
        {
            let mut entries = self.entries();
            if let Some(entry) = entries.iter_mut().find(|e| e.id == id) {
                entry.state = ExtensionState::Failed;
                entry.detail = Some(why);
                entry.target = None;
                entry.pid = None;
                entry.stop = None;
                entry.crashes = None;
                entry.next_try_at = None;
                entry.hooks.down();
            }
        }
        self.extensions.announce_changed();
    }

    pub(super) fn failed(&self, id: &str, refusal: Refusal) -> Result<ExtensionView, Refusal> {
        self.fail(id, refusal.to_string());
        Err(refusal)
    }

    pub(super) fn view(&self, id: &str) -> Option<ExtensionView> {
        self.entries()
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.view(self.product))
    }

    pub(super) fn unknown(&self, id: &str) -> Refusal {
        if self.extensions.contains(id) {
            Refusal::Compiled(id.to_string())
        } else {
            Refusal::UnknownId(id.to_string())
        }
    }
}
