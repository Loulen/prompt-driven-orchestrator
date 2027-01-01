//! In-memory adapters of every port of the trigger context, and the context
//! assembled over them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo_extension_api::{Authorization, RequestParts, TriggerRef};
use pdo_kernel::event_bus::{BroadcastEventBus, EventBus};
use pdo_kernel::extension_host::{
    ExtensionHost, GitCredentials, GitOperation, GitOperationKind, GuardEnd, TriggerSuspension,
};
use pdo_kernel::{Actor, Operation, Verb};
use pdo_platform::domain::audit::{ActorHint, NewAuditEntry};
use pdo_skill::domain::selection::SkillRef;
use pdo_trigger::application::create_trigger::CreateTriggerRequest;
use pdo_trigger::application::ports::{
    AuditTrail, BoxFuture, FetchTarget, GuardRunner, PipelineFacts, Repositories, RunFromTrigger,
    RunNotStarted, SandboxProfiles, Stored, TriggerPipelines, TriggerProjects, TriggerRepository,
    TriggerRuns, TriggerSettings, TriggerSkills,
};
use pdo_trigger::domain::fire_decision::GuardResult;
use pdo_trigger::domain::fire_outcome::OutcomeFilter;
use pdo_trigger::domain::trigger::{FireRecord, NewTrigger, Trigger, TriggerFire, UpdateTrigger};
use pdo_trigger::{Triggers, TriggersOptions, TriggersPorts};
use pdo_workspace::domain::remote_reads::CutReads;
use tokio::sync::broadcast;

/// The Triggers, in memory, newest first.
#[derive(Default)]
pub struct InMemoryTriggers {
    pub triggers: Mutex<Vec<Trigger>>,
    pub fires: Mutex<Vec<TriggerFire>>,
    next: Mutex<u32>,
}

impl InMemoryTriggers {
    pub fn one(&self, id: &str) -> Option<Trigger> {
        self.triggers
            .lock()
            .unwrap()
            .iter()
            .find(|t| t.id == id)
            .cloned()
    }

    pub fn all(&self) -> Vec<Trigger> {
        self.triggers.lock().unwrap().clone()
    }

    pub fn fires_of(&self, id: &str) -> Vec<TriggerFire> {
        let fires = self.fires.lock().unwrap();
        fires
            .iter()
            .rev()
            .filter(|f| f.trigger_id == id)
            .cloned()
            .collect()
    }
}

fn apply(t: &mut Trigger, e: UpdateTrigger) {
    macro_rules! set {
        ($($field:ident),*) => { $(if let Some(v) = e.$field { t.$field = v; })* };
    }
    set!(
        name,
        pipeline_id,
        pipeline_name,
        target_repo,
        project_id,
        target_repos,
        source_branch,
        input_template,
        variables,
        cron,
        guard_command,
        overlap_policy,
        max_concurrent,
        sandbox,
        harness,
        agent_choice,
        skills,
        auto_name,
        next_fire_at,
        enabled
    );
    if let Some(editor) = e.last_editor {
        t.last_editor = Some(editor);
    }
}

fn ready<'a, T: Send + 'a>(value: T) -> BoxFuture<'a, T> {
    Box::pin(async move { value })
}

impl TriggerRepository for InMemoryTriggers {
    fn init(&self) -> BoxFuture<'_, Stored<()>> {
        ready(Ok(()))
    }

    fn create(&self, new: NewTrigger) -> BoxFuture<'_, Stored<Trigger>> {
        let mut next = self.next.lock().unwrap();
        *next += 1;
        let trigger = Trigger {
            id: format!("trg-{}", *next),
            name: new.name,
            pipeline_id: new.pipeline_id,
            pipeline_name: new.pipeline_name,
            target_repo: new.target_repo,
            project_id: new.project_id,
            target_repos: new.target_repos,
            source_branch: new.source_branch,
            input_template: new.input_template,
            variables: new.variables,
            cron: new.cron,
            guard_command: new.guard_command,
            overlap_policy: new.overlap_policy,
            max_concurrent: new.max_concurrent,
            sandbox: new.sandbox,
            harness: new.harness,
            agent_choice: new.agent_choice,
            skills: new.skills,
            auto_name: new.auto_name,
            enabled: true,
            next_fire_at: new.next_fire_at,
            last_fired_at: None,
            last_outcome: None,
            attributes: Default::default(),
            last_editor: new.last_editor,
            suspension: None,
        };
        self.triggers.lock().unwrap().insert(0, trigger.clone());
        ready(Ok(trigger))
    }

    fn get<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Stored<Option<Trigger>>> {
        ready(Ok(self.one(id)))
    }

    fn list(&self) -> BoxFuture<'_, Stored<Vec<Trigger>>> {
        ready(Ok(self.all()))
    }

    fn delete<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Stored<bool>> {
        let mut triggers = self.triggers.lock().unwrap();
        let before = triggers.len();
        triggers.retain(|t| t.id != id);
        ready(Ok(triggers.len() < before))
    }

    fn update<'a>(&'a self, id: &'a str, edit: UpdateTrigger) -> BoxFuture<'a, Stored<()>> {
        if let Some(t) = self
            .triggers
            .lock()
            .unwrap()
            .iter_mut()
            .find(|t| t.id == id)
        {
            apply(t, edit);
        }
        ready(Ok(()))
    }

    fn due<'a>(&'a self, now: &'a str) -> BoxFuture<'a, Stored<Vec<Trigger>>> {
        let now = chrono::DateTime::parse_from_rfc3339(now).unwrap();
        let due = self
            .all()
            .into_iter()
            .filter(|t| t.enabled)
            .filter(|t| {
                t.next_fire_at
                    .as_deref()
                    .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                    .is_some_and(|at| at <= now)
            })
            .collect();
        ready(Ok(due))
    }

    fn set_next_fire<'a>(
        &'a self,
        id: &'a str,
        next_fire_at: Option<&'a str>,
    ) -> BoxFuture<'a, Stored<()>> {
        if let Some(t) = self
            .triggers
            .lock()
            .unwrap()
            .iter_mut()
            .find(|t| t.id == id)
        {
            t.next_fire_at = next_fire_at.map(str::to_string);
        }
        ready(Ok(()))
    }

    fn record_fire<'a>(&'a self, id: &'a str, record: &'a FireRecord) -> BoxFuture<'a, Stored<()>> {
        let mut fires = self.fires.lock().unwrap();
        let fire = TriggerFire {
            id: fires.len() as i64 + 1,
            trigger_id: id.to_string(),
            ts: pdo_kernel::clock::now_iso(),
            outcome: record.outcome.clone(),
            reason: record.reason.clone(),
            run_id: record.run_id.clone(),
            guard_stdout: record.guard_stdout.clone(),
            guard_stderr: record.guard_stderr.clone(),
            guard_exit_code: record.guard_exit_code,
            source: record.source.clone(),
        };
        fires.push(fire);
        if let Some(t) = self
            .triggers
            .lock()
            .unwrap()
            .iter_mut()
            .find(|t| t.id == id)
        {
            t.last_outcome = Some(record.outcome.clone());
        }
        ready(Ok(()))
    }

    fn fires<'a>(
        &'a self,
        id: &'a str,
        filter: &'a OutcomeFilter,
    ) -> BoxFuture<'a, Stored<Vec<TriggerFire>>> {
        let mut fires = self.fires_of(id);
        fires.retain(|f| filter.keeps(&f.outcome));
        ready(Ok(fires))
    }
}

/// A guard that answers what it is told, and remembers what it ran.
pub struct ScriptedGuard {
    pub answer: Mutex<GuardResult>,
    pub ran: Mutex<Vec<(String, PathBuf, Duration)>>,
    /// The environment each run was given, in order.
    pub envs: Mutex<Vec<BTreeMap<String, String>>>,
    /// Never answers, as a guard still running when its request is dropped.
    pub hangs: Mutex<bool>,
}

impl Default for ScriptedGuard {
    fn default() -> Self {
        Self {
            answer: Mutex::new(GuardResult::Pass {
                stdout: "from the guard".into(),
                stderr: String::new(),
            }),
            ran: Mutex::new(Vec::new()),
            envs: Mutex::new(Vec::new()),
            hangs: Mutex::new(false),
        }
    }
}

impl GuardRunner for ScriptedGuard {
    fn run<'a>(
        &'a self,
        command: &'a str,
        cwd: &'a Path,
        env: &'a BTreeMap<String, String>,
        timeout: Duration,
    ) -> BoxFuture<'a, GuardResult> {
        self.envs.lock().unwrap().push(env.clone());
        self.ran
            .lock()
            .unwrap()
            .push((command.to_string(), cwd.to_path_buf(), timeout));
        if *self.hangs.lock().unwrap() {
            return Box::pin(std::future::pending());
        }
        ready(self.answer.lock().unwrap().clone())
    }
}

/// The pause and the guard timeout.
pub struct Settings {
    pub paused: Mutex<bool>,
    pub guard_timeout: Duration,
    /// How many reads of the pause fail first, as a busy store does.
    pub busy_reads: Mutex<usize>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            paused: Mutex::new(false),
            guard_timeout: Duration::from_secs(7),
            busy_reads: Mutex::new(0),
        }
    }
}

impl TriggerSettings for Settings {
    fn paused(&self) -> BoxFuture<'_, Result<bool, String>> {
        let mut busy = self.busy_reads.lock().unwrap();
        if *busy > 0 {
            *busy -= 1;
            return ready(Err("database is locked".to_string()));
        }
        ready(Ok(*self.paused.lock().unwrap()))
    }

    fn set_paused(&self, paused: bool) -> BoxFuture<'_, Result<(), String>> {
        *self.paused.lock().unwrap() = paused;
        ready(Ok(()))
    }

    fn guard_timeout(&self) -> BoxFuture<'_, Duration> {
        ready(self.guard_timeout)
    }
}

/// The pipelines: `(id, name, prompt_required)`, and ids whose document is broken.
#[derive(Default)]
pub struct Pipelines {
    pub known: Mutex<Vec<(String, String, bool)>>,
    pub broken: Mutex<Vec<String>>,
}

impl TriggerPipelines for Pipelines {
    fn resolve(&self, pipeline_id: &str) -> Option<Result<PipelineFacts, String>> {
        if self.broken.lock().unwrap().iter().any(|b| b == pipeline_id) {
            return Some(Err("bad yaml".into()));
        }
        self.known
            .lock()
            .unwrap()
            .iter()
            .find(|(id, _, _)| id == pipeline_id)
            .map(|(_, name, prompt_required)| {
                Ok(PipelineFacts {
                    name: name.clone(),
                    prompt_required: *prompt_required,
                })
            })
    }
}

/// The repositories: every absolute path under `/repos/` is one; the fetches
/// are remembered.
#[derive(Default)]
pub struct Repos {
    pub fetched: Mutex<Vec<Vec<FetchTarget>>>,
    /// For whom each fetch ran, and in which Projet.
    pub fetched_for: Mutex<Vec<(Actor, Option<String>)>>,
    /// Why a remote a cut needs was not read, if one was not.
    pub needed_unread: Mutex<Option<String>>,
}

pub const TARGET_REPO_REQUIRED: &str = "target_repo is required";

impl Repositories for Repos {
    fn required(&self, field: Option<&str>) -> Result<PathBuf, String> {
        match field.map(str::trim) {
            Some(p) if p.starts_with("/repos/") => Ok(PathBuf::from(p)),
            Some(p) if !p.is_empty() => Err(format!("not a git repository: {p}")),
            _ => Err(TARGET_REPO_REQUIRED.to_string()),
        }
    }

    fn refresh<'a>(
        &'a self,
        targets: &'a [FetchTarget],
        editor: &'a Actor,
        project: Option<&'a str>,
    ) -> BoxFuture<'a, Result<CutReads, RunNotStarted>> {
        self.fetched.lock().unwrap().push(targets.to_vec());
        self.fetched_for
            .lock()
            .unwrap()
            .push((editor.clone(), project.map(str::to_string)));
        ready(match &*self.needed_unread.lock().unwrap() {
            Some(reason) => Err(RunNotStarted::refused(reason)),
            None => Ok(CutReads::default()),
        })
    }
}

/// The Projets and their repositories: `members` holds `(path, project)`
/// pairs; a Projet exists when it holds one.
#[derive(Default)]
pub struct Projets {
    pub members: Mutex<Vec<(String, String)>>,
}

impl TriggerProjects for Projets {
    fn refusal<'a>(
        &'a self,
        project: &'a str,
        repo: Option<&'a str>,
    ) -> BoxFuture<'a, Option<String>> {
        let members = self.members.lock().unwrap();
        let refusal = if !members.iter().any(|(_, p)| p == project) {
            Some(format!("unknown project `{project}`"))
        } else {
            repo.filter(|repo| !members.iter().any(|(m, p)| m == repo && p == project))
                .map(|repo| format!("repository `{repo}` is not a member of project `{project}`"))
        };
        ready(refusal)
    }
}

/// The staging profiles: `off`, `minimal`, `full`, and `team`.
pub struct Profiles;

/// The skill bank: holds every skill but those listed as unknown.
#[derive(Default)]
pub struct Bank {
    pub unknown: Mutex<Vec<String>>,
}

impl TriggerSkills for Bank {
    fn foreign<'a>(
        &'a self,
        current: &'a [SkillRef],
        next: &'a [SkillRef],
    ) -> BoxFuture<'a, Result<Option<String>, String>> {
        let unknown = self.unknown.lock().unwrap();
        ready(Ok(next
            .iter()
            .find(|s| !current.iter().any(|c| c.id == s.id) && unknown.contains(&s.id))
            .map(|s| s.id.clone())))
    }
}

impl SandboxProfiles for Profiles {
    fn validate<'a>(&'a self, raw: &'a str) -> BoxFuture<'a, Result<(), String>> {
        let raw = raw.trim();
        ready(match raw {
            "" | "off" | "minimal" | "full" | "team" => Ok(()),
            other => Err(format!("unknown sandbox profile `{other}`")),
        })
    }
}

/// The Runs: how many live per Trigger, and the fires they received.
#[derive(Default)]
pub struct Runs {
    pub live: Mutex<Vec<(String, usize)>>,
    pub started: Mutex<Vec<RunFromTrigger>>,
    pub refusal: Mutex<Option<RunNotStarted>>,
}

impl TriggerRuns for Runs {
    fn live_count<'a>(&'a self, trigger_id: &'a str) -> BoxFuture<'a, usize> {
        let live = self.live.lock().unwrap();
        ready(
            live.iter()
                .find(|(id, _)| id == trigger_id)
                .map_or(0, |(_, n)| *n),
        )
    }

    fn start(&self, fire: RunFromTrigger) -> BoxFuture<'_, Result<String, RunNotStarted>> {
        if let Some(not) = self.refusal.lock().unwrap().clone() {
            return ready(Err(not));
        }
        let mut started = self.started.lock().unwrap();
        started.push(fire);
        ready(Ok(format!("run-{}", started.len())))
    }
}

/// The audit journal.
#[derive(Default)]
pub struct Audit {
    pub entries: Mutex<Vec<NewAuditEntry>>,
}

impl AuditTrail for Audit {
    fn record(&self, entry: NewAuditEntry) -> BoxFuture<'_, ()> {
        self.entries.lock().unwrap().push(entry);
        ready(())
    }
}

/// A host that records what it is asked and refuses when told to (every
/// mutation, never a read; or the reads in one Projet); it
/// suspends the Triggers of `suspended` (API 0.8), as the extension `test`.
#[derive(Default)]
pub struct Host {
    pub refuse: Mutex<bool>,
    /// The one verb it refuses, with this verb as the reason.
    pub refuse_verb: Mutex<Option<Verb>>,
    /// Refuses the reads in this Projet (CORE-5), and only them.
    pub refuse_reads_in: Mutex<Option<String>>,
    pub asked: Mutex<Vec<(Actor, Operation)>>,
    pub suspended: Mutex<std::collections::BTreeMap<String, String>>,
    pub suspension_asks: Mutex<Vec<TriggerRef>>,
    /// The variables it gives the guards of `alice` (the `X_TEST_TOKEN` of an
    /// extension that hands a guard a token).
    pub guard_env: Mutex<BTreeMap<String, String>>,
    /// Every git operation it was asked the environment of, in order.
    pub git_asks: Mutex<Vec<GitOperation>>,
    /// Every guard end it was told, in order.
    pub guard_ends: Mutex<Vec<GuardEnd>>,
}

impl ExtensionHost for Host {
    fn git_credentials(&self, operation: &GitOperation) -> GitCredentials {
        self.git_asks.lock().unwrap().push(operation.clone());
        let env = self.guard_env.lock().unwrap().clone();
        let alice = matches!(&operation.actor, Actor::Identified { id, .. } if id == "alice");
        if operation.kind != GitOperationKind::Guard || !alice || env.is_empty() {
            return GitCredentials::daemon();
        }
        GitCredentials::provided(env, "alice", None)
    }

    fn guard_ended(&self, end: &GuardEnd) {
        self.guard_ends.lock().unwrap().push(end.clone());
    }

    fn identify(&self, _request: &RequestParts) -> Actor {
        Actor::LocalOperator
    }

    fn authorize(&self, actor: &Actor, operation: &Operation) -> Authorization {
        self.asked
            .lock()
            .unwrap()
            .push((actor.clone(), operation.clone()));
        let refused_projet = self.refuse_reads_in.lock().unwrap().clone();
        if operation.is_read() && refused_projet.is_some_and(|p| operation.projects.contains(&p)) {
            return Authorization::deny("the test host refuses this read");
        }
        if self.refuse_verb.lock().unwrap().as_ref() == Some(&operation.verb) {
            return Authorization::deny(format!("the test host refuses {:?}", operation.verb));
        }
        if *self.refuse.lock().unwrap() && !operation.is_read() {
            Authorization::deny("the test host refuses everything")
        } else {
            Authorization::Allow
        }
    }

    fn publish(&self, _event: &serde_json::Value) {}

    fn trigger_suspension(&self, trigger: &TriggerRef) -> Option<TriggerSuspension> {
        self.suspension_asks.lock().unwrap().push(trigger.clone());
        self.suspended
            .lock()
            .unwrap()
            .get(&trigger.id)
            .map(|reason| TriggerSuspension {
                extension: "test".into(),
                reason: reason.clone(),
            })
    }
}

/// The context over fresh fakes, and the fakes.
pub struct World {
    pub triggers: Arc<Triggers>,
    pub store: Arc<InMemoryTriggers>,
    pub guard: Arc<ScriptedGuard>,
    pub settings: Arc<Settings>,
    pub pipelines: Arc<Pipelines>,
    pub repos: Arc<Repos>,
    pub projets: Arc<Projets>,
    pub runs: Arc<Runs>,
    pub bank: Arc<Bank>,
    pub audit: Arc<Audit>,
    pub host: Arc<Host>,
    pub bus: broadcast::Receiver<serde_json::Value>,
}

/// A prompt-optional pipeline every test can fire.
pub const PIPE: &str = "watch-pipe";
/// The repository every test names.
pub const REPO: &str = "/repos/app";

pub fn world() -> World {
    world_with(TriggersOptions {
        repo_root: PathBuf::from("/daemon/root"),
        panic_on_trigger_name: None,
    })
}

pub fn world_with(options: TriggersOptions) -> World {
    let store = Arc::new(InMemoryTriggers::default());
    let guard = Arc::new(ScriptedGuard::default());
    let settings = Arc::new(Settings::default());
    let pipelines = Arc::new(Pipelines::default());
    pipelines.known.lock().unwrap().extend([
        (PIPE.into(), PIPE.into(), false),
        ("weekly-pipe".into(), "Weekly".into(), false),
        ("needs-prompt".into(), "Needs prompt".into(), true),
    ]);
    let repos = Arc::new(Repos::default());
    let projets = Arc::new(Projets::default());
    let runs = Arc::new(Runs::default());
    let bank = Arc::new(Bank::default());
    let audit = Arc::new(Audit::default());
    let host = Arc::new(Host::default());
    let bus = Arc::new(BroadcastEventBus::new(64));
    let rx = bus.subscribe();
    let triggers = Triggers::new(
        TriggersPorts {
            store: store.clone(),
            guards: guard.clone(),
            settings: settings.clone(),
            pipelines: pipelines.clone(),
            repositories: repos.clone(),
            projects: projets.clone(),
            sandbox_profiles: Arc::new(Profiles),
            skills: bank.clone(),
            runs: runs.clone(),
            audit: audit.clone(),
            bus,
            extensions: host.clone(),
        },
        options,
    );
    World {
        triggers,
        store,
        guard,
        settings,
        pipelines,
        repos,
        projets,
        runs,
        bank,
        audit,
        host,
        bus: rx,
    }
}

impl World {
    pub fn refuse(&self) {
        *self.host.refuse.lock().unwrap() = true;
    }

    /// Have the extension refuse the one `verb`.
    pub fn refuse_verb(&self, verb: Verb) {
        *self.host.refuse_verb.lock().unwrap() = Some(verb);
    }

    /// Have the extension suspend `id`, saying `reason`.
    pub fn suspend(&self, id: &str, reason: &str) {
        self.host
            .suspended
            .lock()
            .unwrap()
            .insert(id.to_string(), reason.to_string());
    }

    /// Every message published on the bus so far.
    pub fn announced(&mut self) -> Vec<serde_json::Value> {
        let mut out = Vec::new();
        while let Ok(message) = self.bus.try_recv() {
            out.push(message);
        }
        out
    }

    /// Create a Trigger as the local operator, from the UI; its id.
    pub async fn create(&self, req: CreateTriggerRequest) -> String {
        self.triggers
            .create(&Actor::LocalOperator, ActorHint::Ui, req)
            .await
            .expect("the creation passes")
            .id
    }

    /// Create the standard Trigger (`T`, `watch-pipe`, Monday 04:00).
    pub async fn create_standard(&self) -> String {
        self.create(request(serde_json::json!({}))).await
    }
}

/// A create request: the standard fields, overridden by `extra`.
pub fn request(extra: serde_json::Value) -> CreateTriggerRequest {
    let mut body = serde_json::json!({
        "name": "T",
        "pipeline_id": PIPE,
        "cron": "0 4 * * 1",
        "input_template": "x",
        "target_repo": REPO,
    });
    for (k, v) in extra.as_object().unwrap() {
        if v.is_null() {
            body.as_object_mut().unwrap().remove(k);
        } else {
            body[k] = v.clone();
        }
    }
    serde_json::from_value(body).unwrap()
}

/// The guard of what the Trigger `id` announces, outside any Projet: its read.
pub fn read_guard(id: &str) -> serde_json::Value {
    serde_json::json!({ "resource": "trigger", "verb": "read", "target": id, "projects": [] })
}
