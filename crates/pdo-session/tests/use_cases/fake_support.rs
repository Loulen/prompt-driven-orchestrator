//! The Runs of the Agents de support in memory, and the use cases over them.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use pdo_extension_api::{
    AssignmentRefusal, EndReason, HostedConfig, HostedRefusal, HostedSetAside, OpenSession,
};
use pdo_kernel::Actor;
use pdo_session::application::hosted::{HostedRegistry, HostedRuns};
use pdo_session::application::ports::BoxFuture;
use pdo_session::application::session_ledger::SessionLedger;
use pdo_session::application::support::{
    NotOpened, Patience, Support, SupportAgents, SupportOpening, SupportPlace, SupportRuns,
    SupportSessions,
};
use pdo_session::domain::hosted::HostedRecord;
use pdo_session::domain::names::session_run_session_name;
use pdo_session::domain::support::SUPPORT_OPENER;

use crate::fake_runs::FakeRuns;
use crate::fakes::{FakeHarness, FakeTmux, Host, HostedRecords, Inputs, Questions, Waits};

impl FakeRuns {
    fn place_now(&self) -> SupportPlace {
        let runner = self.runner.lock().unwrap().clone();
        runner.map_or(SupportPlace::Here, SupportPlace::On)
    }

    /// The agent of the Run in preparation `run_id` starts.
    pub fn prepared(&self, run_id: &str) {
        self.on("prepared", run_id, |record| self.start(record))
            .unwrap();
    }

    /// The agent of `run_id` waits for its person.
    pub fn awaits(&self, run_id: &str) {
        self.on("awaits", run_id, |record| {
            record.await_user(None, "t");
        })
        .unwrap();
    }

    /// The agent of `run_id` waits no more.
    pub fn works(&self, run_id: &str) {
        self.on("works", run_id, |record| {
            record.resume("t");
        })
        .unwrap();
    }

    /// The process of `run_id` is gone.
    pub fn gone(&self, run_id: &str) {
        self.on("gone", run_id, |record| {
            record.end(EndReason::Exited, "t");
            self.tmux_of().sessions.lock().unwrap().remove(record.id());
        })
        .unwrap();
    }
}

impl SupportRuns for FakeRuns {
    fn runners_provided(&self) -> bool {
        self.runner.lock().unwrap().is_some()
    }

    fn would_open<'a>(
        &'a self,
        _actor: &'a Actor,
        _opening: &'a SupportOpening,
    ) -> BoxFuture<'a, Result<SupportPlace, AssignmentRefusal>> {
        Box::pin(async move {
            match self.nowhere.lock().unwrap().clone() {
                Some(refusal) => Err(refusal),
                None => Ok(self.place_now()),
            }
        })
    }

    fn open<'a>(
        &'a self,
        actor: &'a Actor,
        session: &'a str,
        opening: &'a SupportOpening,
    ) -> BoxFuture<'a, Result<String, NotOpened>> {
        Box::pin(async move {
            if let Some(refusal) = self.refuse_next.lock().unwrap().take() {
                return Err(NotOpened::Failed(refusal.message));
            }
            let mut config = HostedConfig::default().on_harness(&opening.harness);
            config.model = opening.model.clone();
            config.effort = opening.effort.clone();
            config.prompt = opening.question.clone();
            let open = OpenSession::agent(session).with_config(config);
            let run_id = format!("r{}", self.next());
            let id = session_run_session_name(&run_id);
            let mut record =
                HostedRecord::opening(&id, SUPPORT_OPENER, &open, Path::new("/w"), "t")
                    .executed_by(&run_id, self.live_dir(&run_id));
            record.opened_by(actor, "t");
            self.gestures.lock().unwrap().push(format!("open {run_id}"));
            if !*self.preparing.lock().unwrap() {
                self.start(&mut record);
            }
            self.registry().follow(record, self.next());
            Ok(run_id)
        })
    }

    fn resume<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
        question: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        HostedRuns::resume(self, run_id, actor, question)
    }

    fn set_aside<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.on("set_aside", run_id, |record| {
                record.set_aside(HostedSetAside::new("t"), "t");
                self.tmux_of().sessions.lock().unwrap().remove(record.id());
            })
            .map_err(|refusal| refusal.message)
        })
    }

    fn terminate<'a>(
        &'a self,
        run_id: &'a str,
        actor: Option<&'a Actor>,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        Box::pin(async move {
            self.on("terminate", run_id, |record| {
                record.end_by(EndReason::Terminated, actor, "t");
                self.tmux_of().sessions.lock().unwrap().remove(record.id());
            })
        })
    }

    fn place<'a>(&'a self, _run_id: &'a str) -> BoxFuture<'a, SupportPlace> {
        Box::pin(async move {
            let hook = self.on_next_place.lock().unwrap().take();
            if let Some(hook) = hook {
                hook();
            }
            self.place_now()
        })
    }
}

/// What the Agents de support of a daemon are over.
pub(crate) struct Around {
    pub(crate) tmux: Arc<FakeTmux>,
    pub(crate) host: Arc<Host>,
    pub(crate) runs: Arc<FakeRuns>,
    pub(crate) waits: Arc<Waits>,
    pub(crate) registry: Arc<HostedRegistry>,
    pub(crate) ledger: Arc<SessionLedger>,
    /// Whether its harness declares its input box: only then it is read.
    pub(crate) inputs: Arc<Inputs>,
    pub(crate) questions: Arc<Questions>,
    pub(crate) root: tempfile::TempDir,
}

impl Around {
    pub(crate) fn new(host: Arc<Host>) -> Self {
        let tmux = Arc::new(FakeTmux::default());
        let runs = FakeRuns::over(tmux.clone());
        let ledger = Arc::new(SessionLedger::new(tmux.clone(), host.clone()));
        let store = Arc::new(HostedRecords::default());
        let registry = Arc::new(HostedRegistry::load(store, host.clone()));
        let _ = runs.registry.set(registry.clone());
        Self {
            tmux,
            host,
            runs,
            waits: Arc::default(),
            registry,
            ledger,
            inputs: Inputs::none(),
            questions: Questions::read("claude", None),
            root: tempfile::tempdir().unwrap(),
        }
    }

    /// The same, its agents on `harness`, which shows its input box.
    pub(crate) fn on_harness(mut self, harness: FakeHarness) -> Self {
        self.inputs = if harness.pi_at_work {
            Inputs::pi()
        } else {
            Inputs::claude()
        };
        *self.tmux.harness.lock().unwrap() = Some(harness);
        self
    }

    /// What its harness received, and what its input still holds.
    pub(crate) fn received(&self) -> (Vec<String>, String) {
        let harness = self.tmux.harness.lock().unwrap();
        let harness = harness.as_ref().expect("on a harness");
        (harness.received.clone(), harness.input.clone())
    }

    /// The use cases over it, choosing among `agents`; a second one is the
    /// daemon restarted.
    pub(crate) fn support(&self, agents: Arc<dyn SupportAgents>) -> Support {
        Support::new(
            SupportSessions {
                tmux: self.tmux.clone(),
                runs: self.runs.clone(),
                records: self.registry.clone(),
                waits: self.waits.clone(),
                inputs: self.inputs.clone(),
                questions: self.questions.clone(),
                typing: Arc::default(),
            },
            agents,
            self.host.clone(),
            self.ledger.clone(),
            self.root.path().join("support"),
        )
        .with_patience(Patience {
            reads_within: Duration::from_millis(500),
            follows_within: Duration::from_millis(20),
            look_every: Duration::from_millis(1),
        })
    }

    /// The Run opened last, and the session its terminal is known by.
    pub(crate) fn last(&self) -> (String, String) {
        let record = self.registry.all().pop().expect("a Run opened");
        (record.run.clone().unwrap().run_id, record.id().to_string())
    }
}
