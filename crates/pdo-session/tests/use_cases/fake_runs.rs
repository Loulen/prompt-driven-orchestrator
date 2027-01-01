//! The Runs de session in memory: each gesture on one is written in its
//! session's record, as the log of a Run would leave it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use pdo_extension_api::{
    AssignmentRefusal, EndReason, HostedAsidePhase, HostedConfig, HostedRefusal, HostedSetAside,
    OpenSession, WaitReason,
};
use pdo_kernel::Actor;
use pdo_session::application::hosted::{HostedRegistry, HostedRuns};
use pdo_session::application::ports::BoxFuture;
use pdo_session::domain::hosted::HostedRecord;
use pdo_session::domain::names::session_run_session_name;

use crate::fakes::FakeTmux;

pub struct FakeRuns {
    /// The registry its records follow into, once it exists.
    pub registry: OnceLock<Arc<HostedRegistry>>,
    tmux: Arc<FakeTmux>,
    seq: AtomicI64,
    /// The gestures that reached a Run, in order: `terminate r1`.
    pub gestures: Mutex<Vec<String>>,
    /// No place left: a session that opens waits.
    pub full: Mutex<bool>,
    /// What refuses the next gesture.
    pub refuse_next: Mutex<Option<HostedRefusal>>,
    pub path_refused: Mutex<Option<String>>,
    /// The places the records without a Run gave back.
    pub freed: Mutex<usize>,
    /// The provided Runner that takes every Run, by its name; `None`: the
    /// daemon's machine does.
    pub runner: Mutex<Option<String>>,
    /// Why no Runner takes an agent that opens.
    pub nowhere: Mutex<Option<AssignmentRefusal>>,
    /// Another gesture brings a session back just before the next resume.
    pub back_already: Mutex<bool>,
    /// A Run that resumes stays under way, until [`Self::back`].
    pub resumes_slowly: Mutex<bool>,
    /// A Run that opens stays in preparation.
    pub preparing: Mutex<bool>,
    /// Runs once, when a Run is next asked where it is.
    #[allow(clippy::type_complexity)]
    pub on_next_place: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    root: tempfile::TempDir,
}

impl FakeRuns {
    pub fn over(tmux: Arc<FakeTmux>) -> Arc<Self> {
        Arc::new(Self {
            registry: OnceLock::new(),
            tmux,
            seq: AtomicI64::new(0),
            gestures: Mutex::default(),
            full: Mutex::default(),
            refuse_next: Mutex::default(),
            path_refused: Mutex::default(),
            freed: Mutex::default(),
            runner: Mutex::default(),
            nowhere: Mutex::default(),
            back_already: Mutex::default(),
            resumes_slowly: Mutex::default(),
            preparing: Mutex::default(),
            on_next_place: Mutex::default(),
            root: tempfile::tempdir().unwrap(),
        })
    }

    pub(crate) fn tmux_of(&self) -> &FakeTmux {
        &self.tmux
    }

    pub(crate) fn registry(&self) -> &Arc<HostedRegistry> {
        self.registry.get().expect("the registry is plugged in")
    }

    pub fn gestures(&self) -> Vec<String> {
        self.gestures.lock().unwrap().clone()
    }

    pub fn live_dir(&self, run_id: &str) -> PathBuf {
        self.root.path().join(run_id).join("live")
    }

    pub(crate) fn next(&self) -> i64 {
        self.seq.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Record `gesture` on the Run `run_id` unless it is refused, then what it
    /// `changes` in its session.
    pub(crate) fn on(
        &self,
        gesture: &str,
        run_id: &str,
        change: impl FnOnce(&mut HostedRecord),
    ) -> Result<(), HostedRefusal> {
        if let Some(refusal) = self.refuse_next.lock().unwrap().take() {
            return Err(refusal);
        }
        self.gestures
            .lock()
            .unwrap()
            .push(format!("{gesture} {run_id}"));
        let mut record = self.record(run_id);
        change(&mut record);
        self.registry().follow(record, self.next());
        Ok(())
    }

    /// The session of `run_id` waits for a person, its place given back.
    pub fn set_aside(&self, run_id: &str) {
        self.on("set_aside", run_id, |record| {
            record.await_user(None, "t");
            record.set_aside(HostedSetAside::new("t"), "t");
            self.tmux.sessions.lock().unwrap().remove(record.id());
        })
        .unwrap();
    }

    /// The Run `run_id`, which resumes, is back on its Runner.
    pub fn back(&self, run_id: &str) {
        self.on("back", run_id, |record| {
            record.come_back("t");
            self.start(record);
        })
        .unwrap();
    }

    /// The resume of `run_id` under way is refused, `why`: it stays set aside.
    pub fn resume_refused(&self, run_id: &str, why: &str) {
        self.on("resume_refused", run_id, |record| {
            let aside = record.session.set_aside.as_mut().unwrap();
            aside.phase = HostedAsidePhase::SetAside;
            aside.refusal = Some(why.into());
        })
        .unwrap();
    }

    fn record(&self, run_id: &str) -> HostedRecord {
        self.registry()
            .by_id(&session_run_session_name(run_id))
            .expect("the session of a Run")
    }

    pub(crate) fn start(&self, record: &mut HostedRecord) {
        self.tmux
            .sessions
            .lock()
            .unwrap()
            .insert(record.id().to_string(), String::new());
        record.run("t");
    }
}

impl HostedRuns for FakeRuns {
    fn path_refused(&self) -> Option<String> {
        self.path_refused.lock().unwrap().clone()
    }

    fn open<'a>(
        &'a self,
        extension: &'a str,
        actor: &'a Actor,
        open: &'a OpenSession,
    ) -> BoxFuture<'a, Result<String, HostedRefusal>> {
        Box::pin(async move {
            if let Some(refusal) = self.refuse_next.lock().unwrap().take() {
                return Err(refusal);
            }
            let run_id = format!("r{}", self.next());
            let live = self.live_dir(&run_id);
            std::fs::create_dir_all(&live).unwrap();
            let id = session_run_session_name(&run_id);
            let cwd = self.root.path().join(&run_id);
            let mut record =
                HostedRecord::opening(&id, extension, open, &cwd, "t").executed_by(&run_id, live);
            record.opened_by(actor, "t");
            self.gestures.lock().unwrap().push(format!("open {run_id}"));
            self.registry().follow(record.clone(), self.next());
            if *self.full.lock().unwrap() {
                record.wait_for(Some(WaitReason::new("The machine is full")));
            } else {
                self.start(&mut record);
            }
            self.registry().follow(record, self.next());
            Ok(id)
        })
    }

    fn relaunch<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        Box::pin(async move {
            self.on("relaunch", run_id, |record| {
                record.relaunch(actor, "t");
                self.start(record);
            })
        })
    }

    fn resume<'a>(
        &'a self,
        run_id: &'a str,
        _actor: &'a Actor,
        answer: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        Box::pin(async move {
            let back = std::mem::take(&mut *self.back_already.lock().unwrap());
            let gesture = match answer {
                Some(said) if !back => format!("resume `{said}`"),
                _ => "resume".into(),
            };
            let slowly = *self.resumes_slowly.lock().unwrap();
            self.on(&gesture, run_id, |record| {
                if slowly {
                    let aside = record.session.set_aside.as_mut().unwrap();
                    aside.phase = HostedAsidePhase::Resuming;
                    aside.answered |= answer.is_some();
                    aside.refusal = None;
                    return;
                }
                record.come_back("t");
                self.start(record);
            })?;
            match back {
                true => Err(HostedRefusal::new(409, "the session is not set aside")),
                false => Ok(()),
            }
        })
    }

    fn terminate<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        Box::pin(async move {
            self.on("terminate", run_id, |record| {
                record.end_by(EndReason::Terminated, Some(actor), "t");
                self.tmux.sessions.lock().unwrap().remove(record.id());
            })
        })
    }

    fn configure<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
        config: &'a HostedConfig,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        Box::pin(async move {
            self.on("configure", run_id, |record| {
                record.configure(config.clone(), actor, "t");
            })
        })
    }

    fn zoom<'a>(
        &'a self,
        run_id: &'a str,
        _actor: &'a Actor,
        zoom: u16,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        Box::pin(async move {
            self.on("zoom", run_id, |record| {
                record.zoom(zoom, "t").unwrap();
            })
        })
    }

    fn forget<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        Box::pin(async move { self.on("forget", run_id, |_| {}) })
    }

    fn exited<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let ended = self.on("exited", run_id, |record| {
                record.end(EndReason::Exited, "t");
            });
            assert!(ended.is_ok(), "{ended:?}");
        })
    }

    fn refresh_waits<'a>(&'a self, run_ids: &'a [String]) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            for run_id in run_ids {
                let gesture = format!("refresh {run_id}");
                self.gestures.lock().unwrap().push(gesture);
            }
        })
    }

    fn knows_harness<'a>(&'a self, name: &'a str) -> BoxFuture<'a, bool> {
        Box::pin(async move { name == "claude" })
    }

    fn place_freed(&self) {
        *self.freed.lock().unwrap() += 1;
    }
}
