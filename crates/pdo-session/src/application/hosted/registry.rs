//! The Sessions hébergées the core holds: their records, those of the Runs de
//! session followed from their logs, those of a daemon before them kept in the
//! [`HostedStore`], and the publication of every change of their state.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use pdo_extension_api::{HostedSession, HostedSessionChanged, HostedSessionForgotten};
use pdo_kernel::event_bus::guarded;
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Operation, ResourceKind, Verb};
use tracing::warn;

use super::ports::HostedStore;
use crate::application::session_ledger::SessionLedger;
use crate::domain::hosted::HostedRecord;

/// The records, in the order the sessions were opened. Every change is
/// published: to every extension and, on `/ws`, to the connections that may
/// read the session. A session without a Run is also written to the store and
/// counted for the Cap (through the ledger the Runs read); one with a Run is
/// recorded and counted there.
pub struct HostedRegistry {
    store: Arc<dyn HostedStore>,
    host: Arc<dyn ExtensionHost>,
    ledger: Arc<SessionLedger>,
    held: Mutex<Held>,
}

#[derive(Default)]
struct Held {
    entries: Vec<Entry>,
    /// The keys being opened: `(extension, key)`.
    opening: HashSet<(String, String)>,
    /// The sessions of the Runs forgotten: a late append of one of these logs
    /// brings nothing back.
    forgotten: HashSet<String>,
}

struct Entry {
    record: HostedRecord,
    /// The last event of its Run's log it follows; 0 without a Run.
    seq: i64,
}

impl Held {
    fn records(&self) -> impl Iterator<Item = &HostedRecord> {
        self.entries.iter().map(|e| &e.record)
    }

    fn record(&self, id: &str) -> Option<&HostedRecord> {
        self.records().find(|r| r.id() == id)
    }
}

/// A key being opened: no other session takes it until this is dropped.
pub struct KeyBeingOpened {
    registry: Arc<HostedRegistry>,
    key: (String, String),
}

impl Drop for KeyBeingOpened {
    fn drop(&mut self) {
        self.registry.lock().opening.remove(&self.key);
    }
}

impl HostedRegistry {
    /// The registry over what `store` holds.
    pub fn load(
        store: Arc<dyn HostedStore>,
        host: Arc<dyn ExtensionHost>,
        ledger: Arc<SessionLedger>,
    ) -> Self {
        let entries = store.load().into_iter();
        let held = Held {
            entries: entries.map(|record| Entry { record, seq: 0 }).collect(),
            ..Held::default()
        };
        let registry = Self {
            store,
            host,
            ledger,
            held: Mutex::new(held),
        };
        registry.count();
        registry
    }

    pub fn store(&self) -> &Arc<dyn HostedStore> {
        &self.store
    }

    /// The session `key` of `extension`.
    pub fn find(&self, extension: &str, key: &str) -> Option<HostedRecord> {
        self.lock()
            .records()
            .find(|r| r.session.extension == extension && r.session.key == key)
            .cloned()
    }

    /// The session named `id`.
    pub fn by_id(&self, id: &str) -> Option<HostedRecord> {
        self.lock().record(id).cloned()
    }

    /// Every session of `extension`, in the order they were opened.
    pub fn list(&self, extension: &str) -> Vec<HostedSession> {
        self.lock()
            .records()
            .filter(|r| r.session.extension == extension)
            .map(|r| r.session.clone())
            .collect()
    }

    /// Every record, in order.
    pub fn all(&self) -> Vec<HostedRecord> {
        self.lock().records().cloned().collect()
    }

    /// Whether a live session named `id` is recorded: what keeps it from the
    /// sweep.
    pub fn holds_live(&self, id: &str) -> bool {
        self.lock().record(id).is_some_and(HostedRecord::is_live)
    }

    /// `verb` on the session `id`, as its record has it asked; on that name,
    /// in no Projet, when it is not recorded.
    pub fn operation_on(&self, id: &str, verb: Verb) -> Operation {
        match self.by_id(id) {
            Some(record) => record.target().operation(verb),
            None => Operation::new(ResourceKind::Session, verb).on(id),
        }
    }

    /// The Garde de pilotage of the session `id`; none for a session opened
    /// without one, or a name not recorded.
    pub fn pilot_guard_of(&self, id: &str) -> Option<pdo_kernel::Operation> {
        self.by_id(id).and_then(|r| r.session.pilot_guard)
    }

    /// Hold `key` of `extension` while its session is opened; `None` when a
    /// session has it, or is being opened under it.
    pub fn open_key(self: &Arc<Self>, extension: &str, key: &str) -> Option<KeyBeingOpened> {
        let mut held = self.lock();
        let taken = held
            .records()
            .any(|r| r.session.extension == extension && r.session.key == key);
        let key = (extension.to_string(), key.to_string());
        if taken || !held.opening.insert(key.clone()) {
            return None;
        }
        drop(held);
        Some(KeyBeingOpened {
            registry: self.clone(),
            key,
        })
    }

    /// The session of a Run de session stands as `record` at the event `seq`
    /// of its log: record it and publish it if it changed. An event older than
    /// the last one followed changes nothing (two appends may cross), and a
    /// forgotten session does not come back.
    pub fn follow(&self, record: HostedRecord, seq: i64) {
        {
            let mut held = self.lock();
            if held.forgotten.contains(record.id()) {
                return;
            }
            match held
                .entries
                .iter_mut()
                .find(|e| e.record.id() == record.id())
            {
                Some(entry) if entry.seq > seq => return,
                Some(entry) => {
                    entry.seq = seq;
                    if entry.record == record {
                        return;
                    }
                    entry.record = record.clone();
                }
                None => held.entries.push(Entry {
                    record: record.clone(),
                    seq,
                }),
            }
        }
        self.publish(&record);
    }

    /// The Runs de session `followed` as this daemon starts, each with the
    /// last event of its log: recorded in the order they were opened, without
    /// a word (nothing of them changed).
    pub fn follow_at_boot(&self, followed: Vec<(HostedRecord, i64)>) {
        let mut held = self.lock();
        for (record, seq) in followed {
            if held.record(record.id()).is_none() {
                held.entries.push(Entry { record, seq });
            }
        }
        held.entries.sort_by(|a, b| {
            let opened = |e: &Entry| {
                (
                    e.record.session.created_at.clone(),
                    e.record.id().to_string(),
                )
            };
            opened(a).cmp(&opened(b))
        });
    }

    /// Apply `change` to the record `id`, one without a Run; when it answers
    /// that it changed the record, store and publish it. The record as it now
    /// stands and whether it changed; `None` for an id not recorded. A record
    /// the store refuses is still changed in memory, and the refusal logged:
    /// the session's state is a fact.
    pub fn update(
        &self,
        id: &str,
        change: impl FnOnce(&mut HostedRecord) -> bool,
    ) -> Option<(HostedRecord, bool)> {
        let (record, changed) = {
            let mut held = self.lock();
            let entry = held.entries.iter_mut().find(|e| e.record.id() == id)?;
            let changed = change(&mut entry.record);
            if changed {
                if let Err(e) = self.store.save(&entry.record) {
                    warn!("the hosted session {id} could not be stored: {e}");
                }
            }
            (entry.record.clone(), changed)
        };
        if changed {
            self.count();
            self.publish(&record);
        }
        Some((record, changed))
    }

    /// Take the ended record `id`, one without a Run, out of the sessions: its
    /// key is free for the Run that takes it over. Its state folder stays.
    pub fn take_ended(&self, id: &str) -> Option<HostedRecord> {
        let mut held = self.lock();
        let at = held
            .entries
            .iter()
            .position(|e| e.record.id() == id && e.record.run.is_none() && !e.record.is_live())?;
        Some(held.entries.remove(at).record)
    }

    /// Put back a record [`Self::take_ended`] took: no Run took it over.
    pub fn put_back(&self, record: HostedRecord) {
        self.lock().entries.push(Entry { record, seq: 0 });
    }

    /// Forget the record `id`; nothing for a name not recorded.
    pub fn forget(&self, id: &str) {
        let forgotten = {
            let mut held = self.lock();
            let Some(at) = held.entries.iter().position(|e| e.record.id() == id) else {
                return;
            };
            let record = held.entries.remove(at).record;
            if record.run.is_some() {
                held.forgotten.insert(id.to_string());
            }
            record
        };
        self.gone(forgotten);
    }

    /// The record `forgotten` is out of the sessions for good: its state
    /// folder goes with it, and its forgetting is published.
    pub fn gone(&self, forgotten: HostedRecord) {
        if forgotten.run.is_none() {
            self.store.remove(forgotten.id());
            self.count();
        }
        self.announce(
            &forgotten,
            HostedSessionForgotten::new(forgotten.session.clone()).to_event(),
        );
    }

    fn publish(&self, record: &HostedRecord) {
        self.announce(
            record,
            HostedSessionChanged::new(record.session.clone()).to_event(),
        );
    }

    /// Publish `event` about the session `record`: to every extension and,
    /// on `/ws`, to the connections that may read the session.
    pub fn announce(&self, record: &HostedRecord, event: serde_json::Value) {
        let read = record.target().operation(Verb::Read);
        self.host.announce(guarded(event, &read));
    }

    /// The places taken by the live sessions without a Run: a Run counts its
    /// own.
    fn count(&self) {
        let live = self
            .lock()
            .records()
            .filter(|r| r.run.is_none() && r.is_live())
            .count();
        self.ledger.set_hosted_live(live);
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        match self.held.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}
