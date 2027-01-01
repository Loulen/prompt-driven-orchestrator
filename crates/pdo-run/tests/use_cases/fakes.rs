//! In-memory adapters of every port of the run context.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use pdo_extension_api::{Authorization, RequestParts};
use pdo_harness::agent_choice::ResolvedCombo;
use pdo_kernel::attributes::{Attributes, EntityRef, ExtensionData};
use pdo_kernel::event_bus::EventBus;
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use pdo_pipeline::adapters::watcher::RunPipelineModified;
use pdo_pipeline::domain::pipeline::{parse_pipeline, LoopRegion};
use pdo_run::application::ports::*;
use pdo_run::domain::build_cache::PurgeReport;
use pdo_run::domain::event::{edge_info_from_pipeline, node_def_from_pipeline, Event, EventKind};
use pdo_run::domain::projection::project;
use pdo_run::domain::run_summary::{summarize, RunSummary};
use pdo_run::domain::session_run::scope::Sessions;
use pdo_run::domain::state::{CostStat, LoopCost, RunState};
use pdo_run::{Runs, RunsOptions, RunsPorts};
use pdo_sandbox::application::ports::{SandboxProfileRepository, StoreError};
use pdo_sandbox::domain::profile::draft::ProfileDraft;
use pdo_sandbox::domain::profile::ProfileDiff;
use pdo_session::application::ports::Tmux;
use pdo_skill::domain::delivery::SkippedSkill;
use pdo_skill::domain::selection::ActiveSkill;
use pdo_workspace::domain::declared_env::DeclaredVar;
use pdo_workspace::domain::project::Project;
use pdo_workspace::domain::provisioning::{ProvisioningRules, ProvisioningScope, ScopedRules};
use tokio::sync::{broadcast, mpsc::UnboundedSender, oneshot};

/// The event log, as a list, with the Résumé de Run of each (ADR-0084). A
/// Run listed in `forgotten` refuses every append; `broken` makes every read
/// fail; `failing_summary` makes the next append fail once its event is
/// written, as a failed transaction would: neither the event nor the Résumé
/// stays. `summaries_current` is the mark of a rebuild. `edits_on_reset`
/// announces an edit of the Run's pipeline after every `NodeInvalidated`, and
/// leaves its relay the time to act on it. `read_by_relay` is told of the next
/// read of a Run whose pipeline was edited, held long enough for a gesture made
/// meanwhile to queue behind it.
#[derive(Default)]
pub struct Store {
    pub events: Mutex<Vec<Event>>,
    pub forgotten: Mutex<HashSet<String>>,
    pub broken: bool,
    pub summaries: Mutex<BTreeMap<String, RunSummary>>,
    pub summaries_current: Mutex<bool>,
    pub failing_summary: Mutex<bool>,
    pub edits_on_reset: Mutex<Option<UnboundedSender<RunPipelineModified>>>,
    pub read_by_relay: Mutex<Option<oneshot::Sender<()>>>,
    /// The events of this kind (for a node's: of this `node_id` and `iter`)
    /// wait, on their way into the log, each for a notification.
    pub held: Mutex<Option<Held>>,
    pub pause: Mutex<Option<Arc<Pause>>>,
    /// What another writer appends right after the next read of the log: the
    /// reader decides without it, its own append then meets it.
    pub overtaken_by: Mutex<Vec<Event>>,
}

/// Stops the writer once, right after the first event of `kind` is written.
pub struct Pause {
    pub kind: EventKind,
    pub reached: tokio::sync::Notify,
    pub go: tokio::sync::Notify,
}

pub type Held = (EventKind, Option<(String, i64)>, Arc<tokio::sync::Notify>);

impl Store {
    fn write(&self, event: &Event) -> anyhow::Result<()> {
        if self.forgotten.lock().unwrap().contains(&event.run_id) {
            anyhow::bail!("run {} has been forgotten", event.run_id);
        }
        let mut events = self.events.lock().unwrap();
        let mut stored = event.clone();
        stored.id = Some(events.len() as i64 + 1);
        let mut log: Vec<Event> = events
            .iter()
            .filter(|e| e.run_id == event.run_id)
            .cloned()
            .collect();
        log.push(stored.clone());
        if std::mem::take(&mut *self.failing_summary.lock().unwrap()) {
            anyhow::bail!("failed to write the run summary");
        }
        let mut summaries = self.summaries.lock().unwrap();
        match summarize(&log) {
            Some(summary) => summaries.insert(event.run_id.clone(), summary),
            None => summaries.remove(&event.run_id),
        };
        events.push(stored);
        Ok(())
    }
}

impl EventStore for Store {
    fn append<'a>(&'a self, event: &'a Event) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let held = self.held.lock().unwrap().clone();
            if let Some((kind, lap, released)) = held {
                if event.kind == kind && event.node_id.clone().zip(event.iter) == lap {
                    released.notified().await;
                }
            }
            self.write(event)?;
            let edits = self.edits_on_reset.lock().unwrap().clone();
            if let Some(edits) = edits.filter(|_| event.kind == EventKind::NodeInvalidated) {
                let _ = edits.send(RunPipelineModified {
                    run_id: event.run_id.clone(),
                    kind: "prompt",
                    path: PathBuf::from("worker.md"),
                });
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            let pause = self
                .pause
                .lock()
                .unwrap()
                .take_if(|pause| pause.kind == event.kind);
            if let Some(pause) = pause {
                pause.reached.notify_one();
                pause.go.notified().await;
            }
            Ok(())
        })
    }

    fn append_after<'a>(
        &'a self,
        event: &'a Event,
        last: i64,
    ) -> BoxFuture<'a, anyhow::Result<bool>> {
        Box::pin(async move {
            let log = self.events.lock().unwrap().clone();
            let now = log.iter().rfind(|e| e.run_id == event.run_id);
            if now.and_then(|e| e.id) != Some(last) {
                return Ok(false);
            }
            self.append(event).await.map(|()| true)
        })
    }

    fn events<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, anyhow::Result<Vec<Event>>> {
        Box::pin(async move {
            if self.broken {
                anyhow::bail!("failed to load events");
            }
            let log: Vec<Event> = {
                let mut events = self.events.lock().unwrap();
                let read = events
                    .iter()
                    .filter(|e| e.run_id == run_id)
                    .cloned()
                    .collect();
                events.append(&mut self.overtaken_by.lock().unwrap());
                read
            };
            if log.iter().any(|e| e.kind == EventKind::PipelineModified) {
                let reading = self.read_by_relay.lock().unwrap().take();
                if let Some(reading) = reading {
                    let _ = reading.send(());
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            }
            Ok(log)
        })
    }

    fn run_ids(&self, sessions: Sessions) -> BoxFuture<'_, anyhow::Result<Vec<String>>> {
        Box::pin(async move {
            let mut ids: Vec<String> = self
                .events
                .lock()
                .unwrap()
                .iter()
                .map(|e| e.run_id.clone())
                .collect();
            ids.sort();
            ids.dedup();
            ids.reverse();
            let summaries = self.summaries.lock().unwrap();
            let session = |id: &String| summaries.get(id).is_some_and(|s| s.session.is_some());
            ids.retain(|id| sessions.keeps(session(id)));
            Ok(ids)
        })
    }

    fn live_run_ids(&self, sessions: Sessions) -> BoxFuture<'_, anyhow::Result<Vec<String>>> {
        Box::pin(async move {
            let summaries = self.summaries.lock().unwrap();
            let live = summaries
                .values()
                .filter(|s| s.status.is_live() && sessions.keeps(s.session.is_some()));
            Ok(live.map(|s| s.run_id.clone()).rev().collect())
        })
    }

    fn is_forgotten<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, anyhow::Result<bool>> {
        Box::pin(async move { Ok(self.forgotten.lock().unwrap().contains(run_id)) })
    }

    fn has_children<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            self.events.lock().unwrap().iter().any(|e| {
                e.kind == EventKind::RunStarted
                    && e.payload
                        .as_ref()
                        .and_then(|p| p.get("parent_run_id"))
                        .and_then(|v| v.as_str())
                        == Some(run_id)
            })
        })
    }

    fn child_run_ids<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
    ) -> BoxFuture<'a, anyhow::Result<Vec<String>>> {
        Box::pin(async move {
            if self.broken {
                anyhow::bail!("failed to read the children");
            }
            let field = |e: &Event, key: &str| {
                e.payload
                    .as_ref()
                    .and_then(|p| p.get(key))
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
            };
            let mut ids: Vec<String> = self
                .events
                .lock()
                .unwrap()
                .iter()
                .filter(|e| {
                    e.kind == EventKind::RunStarted
                        && field(e, "parent_run_id").as_deref() == Some(run_id)
                        && field(e, "parent_node_id").as_deref() == Some(node_id)
                })
                .map(|e| e.run_id.clone())
                .collect();
            ids.dedup();
            Ok(ids)
        })
    }

    fn forget<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            self.forgotten.lock().unwrap().insert(run_id.to_string());
            self.events.lock().unwrap().retain(|e| e.run_id != run_id);
            self.summaries.lock().unwrap().remove(run_id);
            Ok(())
        })
    }

    fn summaries(&self, sessions: Sessions) -> BoxFuture<'_, anyhow::Result<Vec<RunSummary>>> {
        Box::pin(async move {
            if self.broken {
                anyhow::bail!("failed to load the run summaries");
            }
            // As the port says: newest `started_at` first, then the Run's
            // first append, then the `run_id`.
            let events = self.events.lock().unwrap();
            let first_append = |run_id: &str| events.iter().position(|e| e.run_id == run_id);
            let mut all: Vec<RunSummary> =
                self.summaries.lock().unwrap().values().cloned().collect();
            all.retain(|s| sessions.keeps(s.session.is_some()));
            all.sort_by(|a, b| {
                (&b.started_at, first_append(&b.run_id), &b.run_id).cmp(&(
                    &a.started_at,
                    first_append(&a.run_id),
                    &a.run_id,
                ))
            });
            Ok(all)
        })
    }

    fn summary<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, anyhow::Result<Option<RunSummary>>> {
        Box::pin(async move { Ok(self.summaries.lock().unwrap().get(run_id).cloned()) })
    }

    fn summaries_current(&self) -> BoxFuture<'_, anyhow::Result<bool>> {
        Box::pin(async move { Ok(*self.summaries_current.lock().unwrap()) })
    }

    fn replace_summaries(&self, all: Vec<RunSummary>) -> BoxFuture<'_, anyhow::Result<()>> {
        Box::pin(async move {
            *self.summaries.lock().unwrap() = all
                .into_iter()
                .map(|summary| (summary.run_id.clone(), summary))
                .collect();
            *self.summaries_current.lock().unwrap() = true;
            Ok(())
        })
    }
}

/// What a test runs at each publication, as the bus publishes.
pub type Probe = Box<dyn Fn(&serde_json::Value) + Send + Sync>;

/// The bus, recording what was published; `probe`, when set, runs at each
/// publication, before anyone hears of it.
pub struct Bus {
    pub published: Mutex<Vec<serde_json::Value>>,
    pub probe: Mutex<Option<Probe>>,
    tx: broadcast::Sender<serde_json::Value>,
}

impl Default for Bus {
    fn default() -> Self {
        Self {
            published: Mutex::default(),
            probe: Mutex::default(),
            tx: broadcast::channel(16).0,
        }
    }
}

impl EventBus for Bus {
    fn publish(&self, event: serde_json::Value) {
        if let Some(probe) = self.probe.lock().unwrap().as_ref() {
            probe(&event);
        }
        self.published.lock().unwrap().push(event.clone());
        let _ = self.tx.send(event);
    }

    fn subscribe(&self) -> broadcast::Receiver<serde_json::Value> {
        self.tx.subscribe()
    }
}

/// The disk, as a lines-of-code delta it writes on every Run it fills. A loop
/// has a cost only once `price` is set: these dollars for each lap a member
/// ended. `slow_costs` holds the first readings of it, each on its own.
#[derive(Default)]
pub struct Disk {
    pub filled: Mutex<Vec<(String, usize)>>,
    pub price: Mutex<Option<f64>>,
    pub slow_costs: Mutex<VecDeque<Arc<SlowCost>>>,
}

/// A reading of the costs of a Run that takes time, once it has read the Run.
#[derive(Default)]
pub struct SlowCost {
    pub reached: tokio::sync::Notify,
    pub go: tokio::sync::Notify,
}

impl LiveFacts for Disk {
    fn fill<'a>(&'a self, run: &'a mut RunState, events: &'a [Event]) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.filled
                .lock()
                .unwrap()
                .push((run.run_id.clone(), events.len()));
            run.loc = Some(pdo_run::domain::state::LocStat {
                insertions: 3,
                deletions: 1,
                files_changed: 1,
            });
        })
    }

    fn cost<'a>(
        &'a self,
        _run: &'a RunState,
        _events: &'a [Event],
    ) -> BoxFuture<'a, Option<CostStat>> {
        Box::pin(async move {
            Some(CostStat {
                usd: 1.5,
                partial: false,
                unpriced_models: Vec::new(),
                uncosted_harnesses: Vec::new(),
                by_harness: Vec::new(),
            })
        })
    }

    fn loop_costs<'a>(
        &'a self,
        _run: &'a RunState,
        events: &'a [Event],
        regions: &'a [LoopRegion],
    ) -> BoxFuture<'a, HashMap<String, LoopCost>> {
        Box::pin(async move {
            let Some(price) = *self.price.lock().unwrap() else {
                return HashMap::new();
            };
            let slow = self.slow_costs.lock().unwrap().pop_front();
            if let Some(slow) = slow {
                slow.reached.notify_one();
                slow.go.notified().await;
            }
            let ended = |region: &LoopRegion| {
                let ends = events.iter().filter(|e| e.kind == EventKind::NodeCompleted);
                ends.filter_map(|e| e.node_id.as_ref())
                    .filter(|id| region.members.contains(id))
                    .count() as i64
            };
            let cost = |region: &LoopRegion| LoopCost {
                usd: Some(price * ended(region) as f64),
                estimated: false,
                partial: false,
                unpriced_models: Vec::new(),
                unavailable_reasons: Vec::new(),
                executions: ended(region),
                readable_executions: ended(region),
                members: Vec::new(),
                cap_usd: None,
            };
            regions.iter().map(|r| (r.id.clone(), cost(r))).collect()
        })
    }
}

/// The managers with a live session.
#[derive(Default)]
pub struct Managers(pub Mutex<HashSet<String>>);

impl ManagerSessions for Managers {
    fn exists(&self, run_id: &str) -> bool {
        self.0.lock().unwrap().contains(run_id)
    }
}

/// tmux, as a set of live sessions: every session the context opens is
/// recorded, every kill is recorded, and a session "exists" while it is live.
#[derive(Default)]
pub struct FakeTmux {
    pub live: Mutex<HashSet<String>>,
    pub opened: Mutex<Vec<(String, PathBuf, String)>>,
    pub killed: Mutex<Vec<String>>,
    /// Keystrokes typed with their Enter (`send_keys`): a shell's input.
    pub typed: Mutex<Vec<(String, String)>>,
    /// Text handed over as a bracketed paste then submitted (`paste`): how a
    /// message reaches a harness agent.
    pub pasted: Mutex<Vec<(String, String)>>,
    /// The environment each session was created with (`new-session -e`).
    pub env: Mutex<std::collections::HashMap<String, Vec<(String, String)>>>,
    /// What the terminal of a session shows, while it is live.
    pub panes: Mutex<std::collections::HashMap<String, String>>,
    /// Every session is refused: what failed, then its cause.
    pub refusal: Mutex<Option<(&'static str, &'static str)>>,
    /// Runs once, as the next session opens: how long its launch takes.
    pub on_opening: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Tmux for FakeTmux {
    fn socket(&self) -> &str {
        "pdo-test-fake"
    }
    fn session_path(&self) -> String {
        String::new()
    }
    fn new_session(
        &self,
        name: &str,
        working_dir: &Path,
        script: &str,
        _what: Option<&str>,
    ) -> anyhow::Result<()> {
        let opening = self.on_opening.lock().unwrap().take();
        if let Some(meanwhile) = opening {
            meanwhile();
        }
        if let Some((what, cause)) = *self.refusal.lock().unwrap() {
            return Err(anyhow::anyhow!(cause).context(what));
        }
        self.live.lock().unwrap().insert(name.to_string());
        self.opened.lock().unwrap().push((
            name.to_string(),
            working_dir.to_path_buf(),
            script.to_string(),
        ));
        Ok(())
    }
    fn new_session_with_env(
        &self,
        name: &str,
        working_dir: &Path,
        script: &str,
        what: Option<&str>,
        env: &[(&str, &str)],
    ) -> anyhow::Result<()> {
        self.new_session(name, working_dir, script, what)?;
        self.env.lock().unwrap().insert(
            name.to_string(),
            env.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        );
        Ok(())
    }
    fn session_env(&self, name: &str, var: &str) -> Option<String> {
        if !self.session_exists(name) {
            return None;
        }
        self.env
            .lock()
            .unwrap()
            .get(name)?
            .iter()
            .find(|(k, _)| k == var)
            .map(|(_, v)| v.clone())
    }
    fn kill(&self, name: &str) {
        self.live.lock().unwrap().remove(name);
        self.killed.lock().unwrap().push(name.to_string());
    }
    fn session_exists(&self, name: &str) -> bool {
        self.live.lock().unwrap().contains(name)
    }
    fn server_alive(&self) -> Option<bool> {
        Some(true)
    }
    fn list_pdo_sessions(&self) -> HashSet<String> {
        self.live.lock().unwrap().clone()
    }
    fn capture(&self, name: &str) -> Option<String> {
        let live = self.session_exists(name);
        let panes = self.panes.lock().unwrap();
        panes.get(name).filter(|_| live).cloned()
    }
    fn leave_copy_mode(&self, _name: &str) {}
    fn send_keys(&self, name: &str, text: &str) {
        self.typed
            .lock()
            .unwrap()
            .push((name.to_string(), text.to_string()));
    }
    fn paste(&self, name: &str, text: &str) {
        self.pasted
            .lock()
            .unwrap()
            .push((name.to_string(), text.to_string()));
    }
    fn paste_without_enter(&self, name: &str, text: &str) -> bool {
        self.pasted
            .lock()
            .unwrap()
            .push((name.to_string(), text.to_string()));
        true
    }
    fn press_enter(&self, _name: &str) -> bool {
        true
    }

    fn send_keystroke(&self, _name: &str, _key: &pdo_harness::probes::Keystroke) -> bool {
        true
    }
    fn attach_argv(&self, _name: &str, _ignore_size: bool) -> Vec<String> {
        Vec::new()
    }
    fn attach_command(&self, _name: &str) -> String {
        String::new()
    }
    fn set_client_ignore_size(&self, _client_pid: u32, _ignore_size: bool) -> bool {
        false
    }
}

/// The declared waits the context asked for.
#[derive(Default)]
pub struct Waits(pub Mutex<Vec<(String, String, i64)>>);

impl DeclaredWaits for Waits {
    fn on_completion_not_released<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.0
                .lock()
                .unwrap()
                .push((run_id.to_string(), node_id.to_string(), iter));
        })
    }

    /// No use case of these tests sweeps.
    fn on_swept_turn_end<'a>(
        &'a self,
        _run_id: &'a str,
        _node_id: &'a str,
        _iter: i64,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }

    fn on_secret_requested<'a>(
        &'a self,
        _run_id: &'a str,
        _node_id: &'a str,
        _iter: i64,
        _name: &'a str,
    ) -> BoxFuture<'a, Result<(), pdo_session::domain::declared_wait::WaitRefusal>> {
        Box::pin(async { Ok(()) })
    }
}

/// The Projets, as a list; `broken` makes every read fail. The Projet each
/// provisioning read was asked for is recorded.
#[derive(Default)]
pub struct FakeProjects(
    pub Mutex<Vec<Project>>,
    pub Mutex<bool>,
    pub Mutex<Vec<Option<String>>>,
    /// The variables stored for each Run.
    pub Mutex<BTreeMap<String, Vec<DeclaredVar>>>,
);

impl Projects for FakeProjects {
    fn project<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<Option<Project>, String>> {
        Box::pin(async move {
            if *self.1.lock().unwrap() {
                return Err("the workspace store is unreadable".to_string());
            }
            Ok(self.0.lock().unwrap().iter().find(|p| p.id == id).cloned())
        })
    }

    fn holding<'a>(&'a self, path: &'a str) -> BoxFuture<'a, Result<Vec<Project>, String>> {
        Box::pin(async move {
            if *self.1.lock().unwrap() {
                return Err("the workspace store is unreadable".to_string());
            }
            let spellings = pdo_kernel::repository_path::member_spellings(path);
            for spelling in spellings {
                let holding: Vec<Project> = self
                    .0
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|p| p.has_member(&spelling))
                    .cloned()
                    .collect();
                if !holding.is_empty() {
                    return Ok(holding);
                }
            }
            Ok(Vec::new())
        })
    }

    fn provisioning_rules<'a>(
        &'a self,
        project: Option<&'a str>,
        run: ProvisioningRules,
    ) -> BoxFuture<'a, Result<Vec<ScopedRules>, String>> {
        self.2.lock().unwrap().push(project.map(str::to_string));
        Box::pin(async move {
            Ok(vec![ScopedRules {
                scope: ProvisioningScope::Run,
                rules: run,
            }])
        })
    }

    fn save_run_env<'a>(
        &'a self,
        run_id: &'a str,
        vars: Vec<DeclaredVar>,
    ) -> BoxFuture<'a, Result<(), String>> {
        self.3.lock().unwrap().insert(run_id.to_string(), vars);
        Box::pin(async { Ok(()) })
    }
}

/// The skill bank, and the deliveries asked of it; `broken` makes them fail.
/// `on_delivery` runs once, at the next one: in the middle of a node's launch,
/// after its checks and before its `NodeStarted`.
#[derive(Default)]
pub struct FakeSkills {
    pub broken: Mutex<bool>,
    pub on_delivery: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    pub bank: Mutex<BTreeMap<String, String>>,
    pub delivered: Mutex<Vec<(PathBuf, Vec<String>)>>,
    pub withdrawn: Mutex<Vec<(PathBuf, String)>>,
}

/// An Agent de support's instructions, in one line.
pub struct PlainInstructions;
impl SupportInstructions for PlainInstructions {
    fn instructions<'a>(
        &'a self,
        _dir: &'a Path,
        _away: bool,
    ) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async { Ok("You are the support agent.".to_string()) })
    }
}

impl NodeSkills for FakeSkills {
    fn bank_names(&self) -> BoxFuture<'_, BTreeMap<String, String>> {
        Box::pin(async move { self.bank.lock().unwrap().clone() })
    }
    fn deliver(
        &self,
        worktree: &Path,
        _run_repo_root: &Path,
        _run_id: &str,
        skills: &[ActiveSkill],
    ) -> anyhow::Result<Vec<SkippedSkill>> {
        if *self.broken.lock().unwrap() {
            anyhow::bail!("the disk is full");
        }
        if let Some(meanwhile) = self.on_delivery.lock().unwrap().take() {
            meanwhile();
        }
        self.delivered.lock().unwrap().push((
            worktree.to_path_buf(),
            skills.iter().map(|s| s.id.clone()).collect(),
        ));
        Ok(Vec::new())
    }
    fn withdraw(&self, repo_root: &Path, run_id: &str) -> anyhow::Result<()> {
        self.withdrawn
            .lock()
            .unwrap()
            .push((repo_root.to_path_buf(), run_id.to_string()));
        Ok(())
    }
}

/// No staging profile was ever edited.
#[derive(Default)]
pub struct NoProfiles;

impl SandboxProfileRepository for NoProfiles {
    fn get<'a>(
        &'a self,
        _name: &'a str,
    ) -> pdo_sandbox::application::ports::BoxFuture<'a, Result<Option<ProfileDiff>, StoreError>>
    {
        Box::pin(async { Ok(None) })
    }
    fn list(
        &self,
    ) -> pdo_sandbox::application::ports::BoxFuture<'_, Result<Vec<ProfileDiff>, StoreError>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn upsert<'a>(
        &'a self,
        _name: &'a str,
        _profile: &'a ProfileDraft,
    ) -> pdo_sandbox::application::ports::BoxFuture<'a, Result<ProfileDiff, StoreError>> {
        Box::pin(async { Err(StoreError("read-only in the tests".into())) })
    }
    fn delete<'a>(
        &'a self,
        _name: &'a str,
    ) -> pdo_sandbox::application::ports::BoxFuture<'a, Result<bool, StoreError>> {
        Box::pin(async { Ok(false) })
    }
}

/// The instance settings; `None` reads as an unreadable store.
#[derive(Default)]
pub struct Settings {
    pub defaults: Mutex<Option<InstanceDefaults>>,
    pub profiles: Mutex<BTreeMap<String, ResolvedCombo>>,
    /// The Défaut of each Actor (CORE-381).
    pub actor_defaults: Mutex<Vec<(Actor, String)>>,
}

impl InstanceSettings for Settings {
    fn defaults(&self) -> BoxFuture<'_, Option<InstanceDefaults>> {
        Box::pin(async move { self.defaults.lock().unwrap().clone() })
    }
    fn agent_profiles(&self) -> BoxFuture<'_, BTreeMap<String, ResolvedCombo>> {
        Box::pin(async move { self.profiles.lock().unwrap().clone() })
    }
    fn profile_named<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<Option<ResolvedCombo>, String>> {
        Box::pin(async move {
            Ok(self
                .profiles
                .lock()
                .unwrap()
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, combo)| combo.clone()))
        })
    }
    fn actor_default<'a>(&'a self, actor: &'a Actor) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move {
            self.actor_defaults
                .lock()
                .unwrap()
                .iter()
                .find(|(who, _)| who == actor)
                .map(|(_, id)| id.clone())
        })
    }
}

/// The page mounts: every release recorded, every hold granted.
#[derive(Default)]
pub struct Pages(pub Mutex<Vec<String>>);

impl RunPages for Pages {
    fn hold(&self) -> BoxFuture<'_, Box<dyn Send>> {
        Box::pin(async { Box::new(()) as Box<dyn Send> })
    }
    fn release<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.0.lock().unwrap().push(run_id.to_string());
            Ok(())
        })
    }
}

/// The pipeline watcher: every Run directory registered.
#[derive(Default)]
pub struct Watcher(pub Mutex<Vec<PathBuf>>);

impl RunDirWatch for Watcher {
    fn watch(&self, run_dir: &Path) {
        self.0.lock().unwrap().push(run_dir.to_path_buf());
    }
}

/// The Runner's Purge des caches, in memory: every Run directory it was asked
/// to purge, each answered by the same report (2 caches, 3 000 bytes).
#[derive(Default)]
pub struct Caches(pub Mutex<Vec<PathBuf>>);

impl BuildCaches for Caches {
    fn purge(&self, run_dir: &Path) -> PurgeReport {
        self.0.lock().unwrap().push(run_dir.to_path_buf());
        PurgeReport {
            bytes_freed: 3000,
            purged: vec![
                run_dir.join("worktree/target"),
                run_dir.join("repos/web/target"),
            ],
            errors: Vec::new(),
        }
    }
}

/// A shared pipeline in memory: its YAML and its prompts by node.
pub type SharedPipeline = (String, HashMap<String, String>);

/// The shared pipelines, in memory: `id → (yaml, prompts)`.
#[derive(Default)]
pub struct Shared(pub Mutex<HashMap<String, SharedPipeline>>);

impl SourcePipelines for Shared {
    fn exists(&self, id: &str) -> bool {
        self.0.lock().unwrap().contains_key(id)
    }
    fn named(&self, _name: &str) -> Option<String> {
        None
    }
    fn fingerprint(&self, id: &str) -> Option<String> {
        let shared = self.0.lock().unwrap();
        let (yaml, prompts) = shared.get(id)?;
        Some(pdo_pipeline::domain::fingerprint::fingerprint(
            yaml, prompts,
        ))
    }
    fn overwrite<'a>(
        &'a self,
        _actor: &'a Actor,
        id: &'a str,
        yaml: &'a str,
        prompts: &'a HashMap<String, String>,
    ) -> BoxFuture<'a, Result<(), OverwriteRefusal>> {
        let mut shared = self.0.lock().unwrap();
        let Some(entry) = shared.get_mut(id) else {
            return Box::pin(async { Err(OverwriteRefusal::NotFound) });
        };
        *entry = (yaml.to_string(), prompts.clone());
        Box::pin(async { Ok(()) })
    }
    fn last_version<'a>(
        &'a self,
        id: &'a str,
    ) -> BoxFuture<'a, Option<pdo_pipeline::domain::version::PipelineVersionRef>> {
        let known = self.0.lock().unwrap().contains_key(id);
        Box::pin(async move {
            known.then(|| pdo_pipeline::domain::version::PipelineVersionRef {
                number: 1,
                title: "v1".into(),
            })
        })
    }
    fn import<'a>(
        &'a self,
        _actor: &'a Actor,
        document: &'a str,
        _projects: &'a [String],
    ) -> BoxFuture<'a, Result<String, ImportRefusal>> {
        let id = pdo_pipeline::domain::portable::interpret(document)
            .map(|interpreted| interpreted.pipeline.name)
            .map_err(ImportRefusal::Failed);
        if let Ok(id) = &id {
            let yaml = document.to_string();
            self.0
                .lock()
                .unwrap()
                .insert(id.clone(), (yaml, HashMap::new()));
        }
        Box::pin(async move { id })
    }
}

/// The Triggers, in memory: `(pipeline id, Trigger)`.
#[derive(Default)]
pub struct Triggers(pub Mutex<Vec<(String, PipelineTrigger)>>);

impl PipelineTriggers for Triggers {
    fn firing<'a>(
        &'a self,
        pipeline_id: &'a str,
    ) -> BoxFuture<'a, Result<Vec<PipelineTrigger>, String>> {
        let firing = self
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, _)| id == pipeline_id)
            .map(|(_, trigger)| trigger.clone())
            .collect();
        Box::pin(async move { Ok(firing) })
    }
}

/// An empty bank, as the pipeline context reads it.
pub struct NoBank;

impl pdo_pipeline::application::ports::SkillBank for NoBank {
    fn sidecar_of(
        &self,
        references: &[pdo_skill::domain::selection::SkillRef],
    ) -> (Vec<pdo_skill::domain::sidecar::SidecarSkill>, Vec<String>) {
        (
            Vec::new(),
            references.iter().map(|r| r.id.clone()).collect(),
        )
    }
    fn import_sidecar<'a>(
        &'a self,
        _actor: &'a Actor,
        _pipeline_name: &'a str,
        _references: Vec<pdo_skill::domain::selection::SkillRef>,
        _sidecar: &'a [pdo_skill::domain::sidecar::SidecarSkill],
    ) -> pdo_pipeline::application::ports::BoxFuture<
        'a,
        Result<
            pdo_skill::domain::sidecar::SidecarImportReport,
            pdo_skill::domain::error::SkillError,
        >,
    > {
        Box::pin(async { Ok(Default::default()) })
    }
}

/// An extension host that records every Operation it is asked about, and
/// refuses them all once told to; or only the reads in the Projets
/// `refuse_reads_in`; or reading the disk (`repository` × `read` in no
/// Projet) when `refuse_disk`; or updating the instance settings (the
/// administrator's Operation) when `refuse_admin`.
#[derive(Default)]
pub struct Host {
    pub refuse: Mutex<bool>,
    pub refuse_reads_in: Mutex<Vec<String>>,
    pub refuse_disk: Mutex<bool>,
    pub refuse_admin: Mutex<bool>,
    pub asked: Mutex<Vec<(Actor, Operation)>>,
    /// Each creation told, with its data.
    pub told: Mutex<Vec<(EntityRef, ExtensionData)>>,
    /// Extensions still starting: `started` waits for a notification.
    pub starting: Mutex<Option<Arc<tokio::sync::Notify>>>,
}

impl ExtensionHost for Host {
    fn identify(&self, _request: &RequestParts) -> Actor {
        Actor::LocalOperator
    }
    fn authorize(&self, actor: &Actor, operation: &Operation) -> Authorization {
        self.asked
            .lock()
            .unwrap()
            .push((actor.clone(), operation.clone()));
        let refused_projects = self.refuse_reads_in.lock().unwrap();
        if operation.is_read()
            && operation
                .projects
                .iter()
                .any(|p| refused_projects.contains(p))
        {
            Authorization::deny("the test host refuses this read")
        } else if *self.refuse_disk.lock().unwrap()
            && operation.resource == ResourceKind::Repository
            && operation.is_read()
            && operation.is_outside_projects()
        {
            Authorization::deny("the test host refuses reading the disk")
        } else if *self.refuse_admin.lock().unwrap()
            && operation.resource == ResourceKind::InstanceSettings
            && operation.verb == Verb::Update
        {
            Authorization::deny("the test host refuses administering")
        } else if *self.refuse.lock().unwrap() {
            Authorization::deny("the test host refuses everything")
        } else {
            Authorization::Allow
        }
    }
    fn publish(&self, _event: &serde_json::Value) {}
    fn on_create_with_data(
        &self,
        _actor: &Actor,
        entity: &EntityRef,
        data: &ExtensionData,
    ) -> Attributes {
        let told = (entity.clone(), data.clone());
        self.told.lock().unwrap().push(told);
        Attributes::new()
    }
    fn started(&self) -> pdo_kernel::attributes::BoxFuture<'_, ()> {
        let starting = self.starting.lock().unwrap().clone();
        Box::pin(async move {
            if let Some(starting) = starting {
                starting.notified().await;
            }
        })
    }
}

/// The context over fresh fakes, and the fakes.
pub struct World {
    pub runs: Arc<Runs>,
    pub store: Arc<Store>,
    pub bus: Arc<Bus>,
    pub disk: Arc<Disk>,
    pub managers: Arc<Managers>,
    pub tmux: Arc<FakeTmux>,
    pub waits: Arc<Waits>,
    pub projects: Arc<FakeProjects>,
    pub skills: Arc<FakeSkills>,
    pub settings: Arc<Settings>,
    pub pages: Arc<Pages>,
    pub watcher: Arc<Watcher>,
    pub shared: Arc<Shared>,
    pub triggers: Arc<Triggers>,
    pub host: Arc<Host>,
    pub caches: Arc<Caches>,
    /// The daemon's repo root, a fresh directory.
    pub repo: tempfile::TempDir,
}

pub fn world() -> World {
    world_over(Store::default())
}

pub fn world_over(store: Store) -> World {
    world_built(store, None)
}

/// A [`world`] whose Runners are `runners`, instead of the embedded Runner
/// alone.
pub fn world_on(runners: Arc<pdo_runner::application::RunnerRegistry>) -> World {
    world_built(Store::default(), Some(runners))
}

fn world_built(
    store: Store,
    runners: Option<Arc<pdo_runner::application::RunnerRegistry>>,
) -> World {
    let store = Arc::new(store);
    let bus = Arc::new(Bus::default());
    let disk = Arc::new(Disk::default());
    let managers = Arc::new(Managers::default());
    let tmux = Arc::new(FakeTmux::default());
    let waits = Arc::new(Waits::default());
    let projects = Arc::new(FakeProjects::default());
    let skills = Arc::new(FakeSkills::default());
    let settings = Arc::new(Settings::default());
    let pages = Arc::new(Pages::default());
    let watcher = Arc::new(Watcher::default());
    let shared = Arc::new(Shared::default());
    let triggers = Arc::new(Triggers::default());
    let host = Arc::new(Host::default());
    let caches = Arc::new(Caches::default());
    let repo = tempfile::tempdir().unwrap();
    let runs = Runs::new(
        RunsPorts {
            store: store.clone(),
            bus: bus.clone(),
            live_facts: disk.clone(),
            managers: managers.clone(),
            runners: runners.unwrap_or_else(|| {
                pdo_runner::adapters::embedded::testing::registry_over(
                    tmux.clone(),
                    pdo_runner::adapters::embedded::EmbeddedOptions {
                        daemon_port: 6172,
                        tmux_cmd_override: Some("exec true".into()),
                        docker_cmd_override: None,
                        sandbox_home_override: Some(repo.path().join("home")),
                        pdo_bin_override: None,
                        private_dirs: None,
                    },
                )
            }),
            sessions: Arc::new(
                pdo_session::application::session_ledger::SessionLedger::new(
                    tmux.clone(),
                    host.clone(),
                ),
            ),
            session_records: Arc::new(NoSessionRecords),
            waits: waits.clone(),
            projects: projects.clone(),
            skills: skills.clone(),
            support: Arc::new(PlainInstructions),
            sandbox_profiles: Arc::new(NoProfiles),
            settings: settings.clone(),
            bank: Arc::new(NoBank),
            pages: pages.clone(),
            run_dirs: watcher.clone(),
            self_writes: pdo_pipeline::adapters::self_writes::SelfWrites::new(),
            source_pipelines: shared.clone(),
            pipeline_triggers: triggers.clone(),
            extensions: host.clone(),
            build_caches: caches.clone(),
        },
        RunsOptions {
            daemon_port: 6172,
            allowed_ws_origins: Vec::new(),
            repo_root: repo.path().to_path_buf(),
            ..RunsOptions::default()
        },
    );
    World {
        runs,
        store,
        bus,
        disk,
        managers,
        tmux,
        waits,
        projects,
        skills,
        settings,
        pages,
        watcher,
        shared,
        triggers,
        host,
        caches,
        repo,
    }
}

pub fn event(run_id: &str, kind: EventKind, node_id: Option<&str>) -> Event {
    Event {
        id: None,
        run_id: run_id.into(),
        ts: "2026-09-27T12:00:00.000Z".into(),
        kind,
        node_id: node_id.map(String::from),
        iter: node_id.map(|_| 1),
        payload: None,
    }
}

/// A `RunStarted` with one agent node, `worker`.
pub fn run_started(run_id: &str) -> Event {
    let mut started = event(run_id, EventKind::RunStarted, None);
    started.payload = Some(serde_json::json!({
        "pipeline_name": "p",
        "node_defs": [{
            "id": "worker", "node_type": "agent", "inputs": [], "outputs": [],
            "view_x": null, "view_y": null
        }],
        "edges": [],
    }));
    started
}

/// `start → worker → second → end`: two agent nodes in a row, both working in
/// the Run's shared worktree.
pub const RELAY: &str = r#"name: relay
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: worker
    name: Worker
    type: agent
    isolated_worktree: false
    inputs:
      - name: task
    outputs:
      - name: out
  - id: second
    name: Second
    type: agent
    isolated_worktree: false
    inputs:
      - name: task
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: worker, port: task }
  - source: { node: worker, port: out }
    target: { node: second, port: task }
  - source: { node: second, port: out }
    target: { node: end, port: result }
"#;

/// A started Run of the [`RELAY`] pipeline in the world's repository: its
/// run-scoped pipeline and prompts, its worktree, its `RunStarted`.
pub async fn seed_relay(w: &World, run_id: &str) {
    seed_relay_in(w, run_id, None).await
}

/// [`seed_relay`], the Run launched in the Projet `project` (ADR-0087).
pub async fn seed_relay_in(w: &World, run_id: &str, project: Option<&str>) {
    seed_relay_with(w, run_id, serde_json::json!({ "project_id": project })).await
}

/// [`seed_relay`], `fields` added to its `RunStarted`.
pub async fn seed_relay_with(w: &World, run_id: &str, fields: serde_json::Value) {
    let repo = w.repo.path();
    let run_dir = repo.join(".pdo").join("runs").join(run_id);
    std::fs::create_dir_all(run_dir.join("worktree").join(".pdo").join("artifacts")).unwrap();
    std::fs::write(run_dir.join("pipeline.yaml"), RELAY).unwrap();
    let prompts = run_dir.join("pipeline.prompts");
    std::fs::create_dir_all(&prompts).unwrap();
    std::fs::write(prompts.join("worker.md"), "Do the work.\n").unwrap();
    std::fs::write(prompts.join("second.md"), "Do the rest.\n").unwrap();
    let mut started = event(run_id, EventKind::RunStarted, None);
    started.payload = Some(serde_json::json!({
        "pipeline_name": "relay",
        "input": "go",
        "target_repo": repo.to_string_lossy(),
    }));
    if let (Some(payload), Some(fields)) = (started.payload.as_mut(), fields.as_object()) {
        for (key, value) in fields {
            payload[key] = value.clone();
        }
    }
    w.runs.append_event().execute(&started).await.unwrap();
}

/// The world's repository as a git repository holding the `relay` pipeline.
pub fn relay_repository(w: &World) {
    let repo = w.repo.path();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(repo)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.email", "test@test.com"]);
    git(&["config", "user.name", "Test"]);
    std::fs::write(repo.join(".gitignore"), ".pdo/\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "init"]);
    let pipelines = repo.join(".pdo").join("pipelines");
    std::fs::create_dir_all(pipelines.join("relay.prompts")).unwrap();
    std::fs::write(pipelines.join("relay.yaml"), RELAY).unwrap();
    std::fs::write(pipelines.join("relay.prompts/worker.md"), "Do the work.\n").unwrap();
    std::fs::write(pipelines.join("relay.prompts/second.md"), "Do the rest.\n").unwrap();
}

/// Write the artifact `node_id`'s `out` port expects, where its agent would.
pub fn write_out(w: &World, run_id: &str, node_id: &str) {
    let dir = w
        .repo
        .path()
        .join(".pdo/runs")
        .join(run_id)
        .join("worktree/.pdo/artifacts")
        .join(node_id)
        .join("iter-1/out");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("output.md"), "artifact\n").unwrap();
}

/// The kinds of the events `run_id`'s log holds, in order.
pub fn kinds(w: &World, run_id: &str) -> Vec<EventKind> {
    w.store
        .events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.run_id == run_id)
        .map(|e| e.kind.clone())
        .collect()
}

/// Poll the log until `check` accepts it (the terminal tails run detached).
pub async fn eventually(w: &World, run_id: &str, what: &str, check: impl Fn(&[EventKind]) -> bool) {
    for _ in 0..200 {
        if check(&kinds(w, run_id)) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!(
        "{what}: never happened; the log holds {:?}",
        kinds(w, run_id)
    );
}

/// A started Run of `yaml` (a variant of [`RELAY`]) in the world's repository.
pub async fn seed_run_of(w: &World, run_id: &str, yaml: &str) {
    seed_relay(w, run_id).await;
    let run_dir = w.repo.path().join(".pdo").join("runs").join(run_id);
    std::fs::write(run_dir.join("pipeline.yaml"), yaml).unwrap();
}

/// A started Run of `yaml`, its `RunStarted` carrying the frozen graph the
/// way the create path writes it.
pub async fn seed_frozen(w: &World, run_id: &str, yaml: &str) {
    let repo = w.repo.path();
    let run_dir = repo.join(".pdo").join("runs").join(run_id);
    std::fs::create_dir_all(run_dir.join("worktree").join(".pdo").join("artifacts")).unwrap();
    std::fs::write(run_dir.join("pipeline.yaml"), yaml).unwrap();
    let prompts = run_dir.join("pipeline.prompts");
    std::fs::create_dir_all(&prompts).unwrap();
    let pipeline = parse_pipeline(yaml).unwrap().pipeline;
    for node in &pipeline.nodes {
        std::fs::write(prompts.join(format!("{}.md", node.id)), "Do it.\n").unwrap();
    }
    let node_defs: Vec<_> = pipeline.nodes.iter().map(node_def_from_pipeline).collect();
    let edges: Vec<_> = pipeline.edges.iter().map(edge_info_from_pipeline).collect();
    let mut started = event(run_id, EventKind::RunStarted, None);
    started.payload = Some(serde_json::json!({
        "pipeline_name": pipeline.name,
        "input": "go",
        "target_repo": repo.to_string_lossy(),
        "node_defs": node_defs,
        "edges": edges,
    }));
    if pipeline.wait_for_started_nodes {
        started.payload.as_mut().unwrap()["wait_for_started_nodes"] = serde_json::json!(true);
    }
    w.runs.append_event().execute(&started).await.unwrap();
}

pub fn state(w: &World, run_id: &str) -> RunState {
    let events: Vec<_> = w
        .store
        .events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.run_id == run_id)
        .cloned()
        .collect();
    project(&events).unwrap()
}

/// The worktree of `run_id`.
pub fn worktree(w: &World, run_id: &str) -> std::path::PathBuf {
    w.repo
        .path()
        .join(".pdo/runs")
        .join(run_id)
        .join("worktree")
}

/// Let the detached completion tails run to the end.
pub async fn settle() {
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
}

/// Make every event of the log `secs` old at least, as after that long a silence.
pub fn age(w: &World, secs: i64) {
    let then = (chrono::Utc::now() - chrono::Duration::seconds(secs))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    for event in w.store.events.lock().unwrap().iter_mut() {
        event.ts = then.clone();
    }
}

/// No session is executed by a Run.
struct NoSessionRecords;

impl pdo_run::application::ports::SessionRecords for NoSessionRecords {
    fn follow(&self, _: pdo_session::domain::hosted::HostedRecord, _: i64) {}
    fn follow_at_boot(&self, _: Vec<(pdo_session::domain::hosted::HostedRecord, i64)>) {}
    fn by_id(&self, _: &str) -> Option<pdo_session::domain::hosted::HostedRecord> {
        None
    }
    fn forget(&self, _: &str) {}
    fn all(&self) -> Vec<pdo_session::domain::hosted::HostedRecord> {
        Vec::new()
    }
}
