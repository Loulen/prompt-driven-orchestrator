//! The Marketplace: the Sources, what they publish, and the install of one
//! version. The HTTP layer (`http.rs`) and nothing else calls it.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use futures_util::future::join_all;

use crate::installed::ExtensionSupervisor;

use super::address::SourceAddress;
use super::catalogue::{current_target, Catalogue};
use super::client::{Access, ReadError, SourceClient, Token};
use super::error::MarketError;
use super::index::Index;
use super::sources::{SourceRecord, SourceStore};
use super::view::{SourceAccess, SourceView, UpdatingView};

/// What the last read of a Source found.
pub(super) struct Read {
    pub(super) at: String,
    pub(super) outcome: Result<Catalogue, ReadError>,
}

pub struct Marketplace {
    pub(super) supervisor: Arc<ExtensionSupervisor>,
    pub(super) client: SourceClient,
    pub(super) store: OnceLock<SourceStore>,
    /// Serializes the gestures that change the list of Sources.
    pub(super) changes: tokio::sync::Mutex<()>,
    pub(super) reads: Mutex<BTreeMap<String, Arc<Read>>>,
    pub(super) target: Option<&'static str>,
    /// The changes of version in progress, by extension id.
    pub(super) updating: Mutex<BTreeMap<String, UpdatingView>>,
    /// The Sources par défaut the Distribution declares, canonical.
    defaults: Vec<String>,
}

impl Marketplace {
    pub fn new(supervisor: Arc<ExtensionSupervisor>, client: SourceClient) -> Self {
        Self {
            supervisor,
            client,
            store: OnceLock::new(),
            changes: tokio::sync::Mutex::new(()),
            reads: Mutex::default(),
            target: current_target(),
            updating: Mutex::default(),
            defaults: Vec::new(),
        }
    }

    /// The Sources par défaut this instance lists from its first start, as
    /// [`super::check_default_sources`] wrote them.
    pub fn with_default_sources(mut self, defaults: Vec<String>) -> Self {
        self.defaults = defaults;
        self
    }

    /// A Marketplace reading the hosts `PDO_EXTENSION_SOURCE_API` and
    /// `PDO_EXTENSION_SOURCE_RAW` name, GitHub's by default.
    pub fn from_env(supervisor: Arc<ExtensionSupervisor>) -> Self {
        Self::new(supervisor, SourceClient::from_env())
    }

    /// Know where the Sources are kept (under the home, else the repo root),
    /// then list the Sources par défaut this instance never offered. Nothing
    /// is read here: a default is read like any Source, when it is asked for,
    /// so the daemon starts without network.
    pub fn boot(&self, home_root: Option<&Path>, repo_root: &Path) {
        let root = super::sources_root_of(home_root, repo_root);
        if self.store.set(SourceStore::new(root)).is_err() {
            tracing::warn!("the Marketplace was started twice; the second start is ignored");
            return;
        }
        let Some(store) = self.store.get() else {
            return;
        };
        match store.offer_defaults(&self.defaults) {
            Ok(listed) => {
                for source in listed {
                    tracing::info!("extension Source `{source}` listed by default");
                }
            }
            Err(e) => tracing::error!("the default extension Sources cannot be listed: {e}"),
        }
    }

    pub(super) fn store(&self) -> Result<&SourceStore, MarketError> {
        self.store
            .get()
            .ok_or_else(|| MarketError::Disk("the daemon is not ready for Sources yet".into()))
    }

    fn reads(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Arc<Read>>> {
        self.reads.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn read_of(&self, repo: &str) -> Option<Arc<Read>> {
        self.reads().get(repo).cloned()
    }

    // ---- the Sources -------------------------------------------------------

    /// The Sources, each read at least once (a Source never read is read now).
    pub async fn sources(&self) -> Result<Vec<SourceView>, MarketError> {
        self.read_missing().await?;
        let records = self.store()?.load();
        Ok(records.iter().map(|r| self.view_of(r)).collect())
    }

    fn view_of(&self, record: &SourceRecord) -> SourceView {
        let read = self.read_of(&record.repo);
        let (extension_count, last_read_at, error) = match read.as_deref() {
            None => (0, None, None),
            Some(Read { at, outcome: Ok(c) }) => {
                (c.extensions.len() as u32, Some(at.clone()), None)
            }
            Some(Read {
                at,
                outcome: Err(e),
            }) => (0, Some(at.clone()), Some(e.to_string())),
        };
        SourceView {
            repo: record.repo.clone(),
            access: if record.private {
                SourceAccess::Private
            } else {
                SourceAccess::Public
            },
            extension_count,
            last_read_at,
            error,
            default: record.default,
        }
    }

    /// Add a Source (`owner/name` or the https address of an index): public, or
    /// private with `token`. It is read at once; a
    /// Source that cannot be read is still added, with its error shown.
    pub async fn add(&self, repo: &str, token: Option<&str>) -> Result<SourceView, MarketError> {
        let repo = SourceAddress::parse(repo)
            .map_err(MarketError::Invalid)?
            .canonical();
        let token = match token {
            Some(raw) => Some(Token::new(raw).ok_or_else(|| {
                MarketError::Invalid("the token is empty: leave it out for a public Source".into())
            })?),
            None => None,
        };
        let record = {
            let _changing = self.changes.lock().await;
            let store = self.store()?;
            let mut records = store.load();
            if records.iter().any(|r| r.repo.eq_ignore_ascii_case(&repo)) {
                return Err(MarketError::AlreadyAdded(repo));
            }
            let record = SourceRecord {
                repo: repo.clone(),
                private: token.is_some(),
                default: false,
            };
            store
                .set_token(&repo, token.as_ref())
                .map_err(|e| MarketError::Disk(format!("cannot keep the token: {e}")))?;
            records.push(record.clone());
            store
                .save(&records)
                .map_err(|e| MarketError::Disk(format!("cannot keep the Source: {e}")))?;
            record
        };
        self.read(&record.repo).await;
        Ok(self.view_of(&record))
    }

    /// Remove a Source. The extensions installed from it keep running and say
    /// they have no Source.
    pub async fn remove(&self, repo: &str) -> Result<usize, MarketError> {
        let _changing = self.changes.lock().await;
        let store = self.store()?;
        let mut records = store.load();
        let before = records.len();
        records.retain(|r| r.repo != repo);
        if records.len() == before {
            return Err(MarketError::NotFound(format!("`{repo}` is not a Source")));
        }
        store
            .save(&records)
            .map_err(|e| MarketError::Disk(format!("cannot forget the Source: {e}")))?;
        store
            .set_token(repo, None)
            .map_err(|e| MarketError::Disk(format!("cannot forget the token: {e}")))?;
        self.reads().remove(repo);
        Ok(self.supervisor.detach_source(repo))
    }

    /// Replace the token of a Source (which becomes private), then read it again.
    pub async fn replace_token(&self, repo: &str, token: &str) -> Result<SourceView, MarketError> {
        let token = Token::new(token)
            .ok_or_else(|| MarketError::Invalid("the token is empty".to_string()))?;
        let record = {
            let _changing = self.changes.lock().await;
            let store = self.store()?;
            let mut records = store.load();
            let record = records
                .iter_mut()
                .find(|r| r.repo == repo)
                .ok_or_else(|| MarketError::NotFound(format!("`{repo}` is not a Source")))?;
            record.private = true;
            let record = record.clone();
            store
                .set_token(repo, Some(&token))
                .map_err(|e| MarketError::Disk(format!("cannot keep the token: {e}")))?;
            store
                .save(&records)
                .map_err(|e| MarketError::Disk(format!("cannot keep the Source: {e}")))?;
            record
        };
        self.read(repo).await;
        Ok(self.view_of(&record))
    }

    /// Read again one Source, or all of them.
    pub async fn refresh(&self, repo: Option<&str>) -> Result<Vec<SourceView>, MarketError> {
        let records = self.store()?.load();
        if let Some(repo) = repo {
            if !records.iter().any(|r| r.repo == repo) {
                return Err(MarketError::NotFound(format!("`{repo}` is not a Source")));
            }
        }
        let wanted: Vec<&SourceRecord> = records
            .iter()
            .filter(|r| repo.is_none_or(|repo| r.repo == repo))
            .collect();
        join_all(wanted.iter().map(|r| self.read(&r.repo))).await;
        Ok(wanted.into_iter().map(|r| self.view_of(r)).collect())
    }

    pub(super) async fn read_missing(&self) -> Result<(), MarketError> {
        let records = self.store()?.load();
        let missing: Vec<&SourceRecord> = records
            .iter()
            .filter(|r| self.read_of(&r.repo).is_none())
            .collect();
        join_all(missing.iter().map(|r| self.read(&r.repo))).await;
        Ok(())
    }

    /// Read `repo`'s index and keep what it publishes. A failure is kept as
    /// the Source's error; it touches no other Source.
    async fn read(&self, repo: &str) {
        let token = self.store.get().and_then(|s| s.token(repo));
        let outcome = self.read_index(repo, token.as_ref()).await;
        if let Err(e) = &outcome {
            tracing::warn!("extension Source `{repo}` cannot be read: {e}");
        }
        let read = Arc::new(Read {
            at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            outcome,
        });
        // Removed while it was read: nothing to keep.
        let still_there = self
            .store
            .get()
            .is_some_and(|s| s.load().iter().any(|r| r.repo == repo));
        if still_there {
            self.reads().insert(repo.to_string(), read);
        }
    }

    async fn read_index(&self, repo: &str, token: Option<&Token>) -> Result<Catalogue, ReadError> {
        let address = self.address_of(repo)?;
        let bytes = self.client.index(&address, token).await?;
        let local = self.client.access(&address, token.cloned()).local();
        let index = Index::parse(&bytes, local).map_err(ReadError::Other)?;
        Ok(Catalogue::from_index(index))
    }

    /// How the Source `repo` is read: its token and the host it goes to.
    pub(super) fn access_to(&self, repo: &str) -> Result<Access, MarketError> {
        let address = self
            .address_of(repo)
            .map_err(|e| MarketError::Source(e.to_string()))?;
        let token = self.store()?.token(repo);
        Ok(self.client.access(&address, token))
    }

    /// A persisted Source as an address.
    fn address_of(&self, source: &str) -> Result<SourceAddress, ReadError> {
        SourceAddress::from_stored(source)
            .ok_or_else(|| ReadError::Other(format!("`{source}` is not a Source PDO can read")))
    }
}
