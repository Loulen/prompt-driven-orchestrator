//! The Runners of the test extension (API 0.41): the core's fixture for the
//! seam « an extension provides Runners ».
//!
//! - **`runner_provider`**: once a test enabled it ([`Runners::enable`]), every
//!   Run is assigned to the Runner [`RUNNER`] (a relaunch to the Runner the
//!   test says, [`RunnerSetup::relaunch_to`]); otherwise to the embedded one.
//!   Every request is recorded ([`Runners::requests`]).
//! - **Full or refusing** (API 0.46): [`Runners::answer`] has it answer
//!   [`Answer::Wait`] (every Runner full) or [`Answer::Refuse`] (nobody can
//!   carry the Run) to every new Run, sandboxed or not, enabled or not;
//!   [`Runners::place_freed`] signals a place through its
//!   `Host::runner_place_freed`. `PUT /ext/test/runners {"answer": "runner" |
//!   "wait" | "refuse", "reason"?, "remedy"?}` and `POST
//!   /ext/test/runners/place-freed` do the same while a daemon runs; `GET
//!   /ext/test/runners/requests` lists the requests it was asked, with the
//!   harness of each (API 0.46), every harness it can launch (API 0.47) and the
//!   nodes that run on each harness but the Run's (API 0.51).
//! - **`open_link`**: spawns that Runner — `pdo runner` in a **child process**
//!   (this test binary, re-run on [`runner_child`] alone, which calls
//!   `pdo::main_from(["pdo", "runner", …])` with the test extension) — and
//!   links it over a local TCP socket, one JSON [`RunnerFrame`] per line. The
//!   link can be cut and restored without closing ([`Runners::cut`]): frames
//!   are dropped both ways meanwhile. A frame over 16 MiB breaks the link,
//!   as a WebSocket transport's (CORE-504).
//! - When the child exits (killed by [`Runners::kill`], or on its own), the
//!   link closes and the provider declares the Runner lost through its
//!   `Host::runner_lost`; with [`RunnerSetup::exit_stops_its_sessions`], it
//!   first stops the tmux sessions the process left, as its machine gone (a
//!   drained Runner's exit, no loss, keeps them).
//! - **Presumed lost** ([`Runners::presume_lost`]): declared lost through
//!   `Host::runner_lost` while its process lives on; the daemon closes the
//!   link, the process links again on the same listener, and the next
//!   `open_link` of that Runner (a relaunch to it, or the core reaching it
//!   again) accepts it there: the same process, its sessions and clones, on a
//!   new link. With [`RunnerSetup::relink_signals`], the provider sees the
//!   process link again and signals it as a real provider does, through
//!   `Host::runner_place_freed` (CORE-502); a frozen process (`SIGSTOP`) links
//!   again once thawed.
//! - **An older Runner** ([`RunnerSetup::declares_nothing`]): the sessions
//!   its `Welcome` declares (revision 5) are dropped on the way; with
//!   [`RunnerSetup::says_revision`], its `Welcome` says that revision, and
//!   below 10 the versions of its harnesses are dropped too (its `Welcome`'s
//!   and its `harness_versions` events). Below 12 it carries no Run without a
//!   repository: such a Run goes to [`RunnerSetup::fit`], or waits, unless
//!   the provider [`RunnerSetup::ignores_unfit`].
//! - **The harnesses of the Runner**: its `pdo runner` probes those on its
//!   own harness `PATH` (`PDO_HARNESS_PROBE_PATH` in [`RunnerSetup::env`],
//!   never inherited from the test's environment), every
//!   `--harness-probe-ms` in [`RunnerSetup::args`].
//! - **`runner_name`**: [`RUNNER_NAME`] for [`RUNNER`], the id otherwise.
//! - **`forget`**: recorded ([`Runners::forgotten`]).
//! - **A Run set aside** (ADR-0133): [`Runners::set_aside`] (or `POST
//!   /ext/test/runners/set-aside {"run_id", "turn_delay_ms"?}`) asks it
//!   through `Host::set_aside_run`; its Reprise goes to the Runner it left,
//!   or to [`RunnerSetup::resume_to`] (`PUT /ext/test/runners/resume {"to":
//!   "test-runner-b"}`, `null` for the one it left). `{"answer":
//!   "embedded"}` places the next Runs on the embedded Runner. With
//!   [`Answer::EmbeddedPlaces`], it has so many places, which the provider
//!   counts itself, from what it is asked and the events it hears.
//! - With [`RunnerSetup::writer_task`], the daemon's end of the link writes
//!   from a task of the daemon's tokio runtime, fed by a channel: its `send`
//!   only wakes that task.
//! - **`runner_transport`** (in the child): connects to the address
//!   `--connect` names, and writes the inherited sessions the core declares
//!   stopped (ADR-0133) where [`Runners::declared_inherited`] reads them.
//! - **The Drain** (ADR-0133): [`Runners::terminate`] sends the Runner its
//!   stop signal, [`Runners::drain`] asks it through `Host::drain_runner`;
//!   `runner_draining` and `runner_drained` are recorded
//!   ([`Runners::drains`], [`Runners::drained`]), and so is
//!   `runner_drain_lifted` ([`Runners::lifted`]). [`Runners::relaunch`] asks
//!   `Host::relaunch_node`. With [`RunnerSetup::drained_exit_is_no_loss`], a
//!   Runner whose process exits once drained is not declared lost (it had no
//!   Run left to lose); with [`RunnerSetup::forget_frees_a_place`], each
//!   `forget` signals a place freed. [`Runners::hold`] keeps a Runner from
//!   linking (its machine stopped): `open_link` fails, as for a Runner not
//!   connected, until released; [`Runners::disconnect`] closes its open link
//!   first, no loss declared.
//! - **Slow or failing clones** (CORE-441): the Runner's `PATH` starts with a
//!   `git` that, for a clone, waits then fails as [`Runners::clone_as`] (or
//!   `PUT /ext/test/runners/clone {"delay_ms", "fail"}`) says, then runs the
//!   real git.
//! - **Slow launches** (CORE-506): the Runner's `PATH` starts with a `tmux`
//!   that, for a `new-session`, first waits as [`Runners::launch_as`] (or
//!   `PUT /ext/test/runners/launch {"delay_ms"}`) says, then runs the real
//!   tmux: a session *en lancement* for that long.
//! - **The Capacité** (`RunnerProvider::capacity`): none until a test gives
//!   one ([`Runners::give_capacity`], or `PUT /ext/test/runners/capacity`
//!   with the [`RunnerCapacity`] as JSON, `null` for none, `{"panic": true}`
//!   for a provider that panics); each change is signalled through
//!   `Host::runner_capacity_changed`.
//! - **Why a Run waits** (`RunnerProvider::wait_reason`): nothing until a test
//!   says it ([`Runners::say_why_it_waits`], or `PUT
//!   /ext/test/runners/wait-reason` with the [`WaitReason`] as JSON, `null`
//!   for none, `{"panic": true}` for a provider that panics).
//! - **No Sandbox** (`RunnerProvider::no_sandbox`): the Runners give one until
//!   a test says why not ([`Runners::give_no_sandbox`], or `PUT
//!   /ext/test/runners/no-sandbox {"why": "no Runner here gives one"|null}`).
//!   The embedded Runner then takes no Run either, unless the test provider
//!   sends one there.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo::extension_api::axum::http::StatusCode;
use pdo::extension_api::axum::routing::{get, post, put};
use pdo::extension_api::axum::{Json, Router};
use pdo::extension_api::{
    Actor, Assignment, AssignmentRefusal, AssignmentRequest, DrainRefusal, DrainReport,
    DrainRequest, FrameLink, FrameSink, Host, LinkDown, NodeRelaunch, RelaunchMechanism,
    RunnerCapacity, RunnerDrain, RunnerFrame, RunnerId, RunnerModeArgs, RunnerProvider,
    SetAsideRefusal, SetAsideRequest, WaitReason,
};

use super::{reaper, Refusal, TestExtension};

/// The id of the test extension's Runner.
pub const RUNNER: &str = "test-runner";

/// How the test extension names [`RUNNER`] to people
/// (`RunnerProvider::runner_name`); any other Runner keeps its id.
pub const RUNNER_NAME: &str = "Test Runner";

/// The largest frame the link carries, as a WebSocket transport's default
/// (tungstenite's `max_frame_size`): past it, the link breaks.
const MAX_FRAME_BYTES: u64 = 16 * 1024 * 1024;

/// The command line of the child, after `pdo runner`, split on `\x1f`.
const ARGS_ENV: &str = "PDO_TEST_RUNNER_ARGS";

/// How a test sets the provider up.
#[derive(Debug, Clone)]
pub struct RunnerSetup {
    /// Where the Runner clones its Runs.
    pub root: PathBuf,
    /// Its `$HOME` (where a harness writes its transcripts).
    pub home: PathBuf,
    /// Its `$TMUX_TMPDIR`: its tmux servers listen under it, never beside
    /// the user's (a live Runner's, a daemon's), so neither the sessions a
    /// `pdo runner` inherits (ADR-0133) nor the servers the provider stops
    /// can be another's. `TMUX_TMPDIR=<it> tmux -L pdo-<port>` reaches them.
    pub tmux_tmpdir: PathBuf,
    /// The tail of its node sessions (`--tmux-cmd`), as the daemon's.
    pub tmux_cmd: Option<String>,
    /// Where a relaunch after a loss goes: `None` for the embedded Runner.
    pub relaunch_to: Option<String>,
    /// Where the Reprise of a Run set aside goes: `None` for the Runner it
    /// left.
    pub resume_to: Option<String>,
    /// How long an agent's `pdo complete` waits for the daemon on the Runner.
    pub completion_wait_ms: u64,
    /// How often its transcripts are relayed (`--transcript-ms`): long, the
    /// daemon's mirror lags the Runner's transcript (CORE-532).
    pub transcript_ms: u64,
    /// The daemon's end writes from a tokio task its `send` wakes.
    pub writer_task: bool,
    /// More environment of the Runner's process (its `PATH` of harnesses).
    pub env: Vec<(String, String)>,
    /// Variables the Runner's process does not inherit from the test's.
    pub env_remove: Vec<String>,
    /// More arguments of `pdo runner` (its `--reference` setting).
    pub args: Vec<String>,
    /// A Runner whose process exits once drained is not declared lost
    /// (ADR-0133): a Drain left it no Run to lose.
    pub drained_exit_is_no_loss: bool,
    /// Each `forget` signals a place freed, as a provider whose place the
    /// Run held is free again.
    pub forget_frees_a_place: bool,
    /// A Runner presumed lost whose process links again is signalled to the
    /// core (`Host::runner_place_freed`), as a real provider does.
    pub relink_signals: bool,
    /// The Runner plays one of before revision 5: it declares no session
    /// when its link opens.
    pub declares_nothing: bool,
    /// The revision the Runner's `Welcome` says, in place of its own: a
    /// Runner of an older `pdo`, as the daemon sees it.
    pub says_revision: Option<u32>,
    /// The Runner a Run goes to when the core says [`RUNNER`] cannot carry it
    /// (`AssignmentRequest::unfit`): it says its own revision, whatever
    /// [`Self::says_revision`]. `None`: the Run waits.
    pub fit: Option<String>,
    /// The provider was built before `AssignmentRequest::unfit`: it names
    /// [`RUNNER`] again.
    pub ignores_unfit: bool,
    /// A Runner whose process exits takes its machine with it: the provider
    /// stops the tmux sessions it left (those under `<root>/<runner>`), but
    /// for a drained exit that is no loss. Off, they run on until a `pdo
    /// runner` started again on that root stops them as inherited
    /// (ADR-0133), or the provider stops.
    pub exit_stops_its_sessions: bool,
    /// How often it beats (`--heartbeat-ms`), its report of the sessions with
    /// each beat; the default of `pdo runner` is 5 000.
    pub heartbeat_ms: u64,
    /// What the daemon's end of its links lets through (CORE-737).
    pub gate: Arc<LinkGate>,
}

/// The gate of a Runner's links, at the daemon's end (CORE-737): the reports
/// of its sessions held back, and the last one, which ends with the process of
/// the daemon that held it.
#[derive(Debug, Default)]
pub struct LinkGate {
    /// The `SessionsProbe`s are dropped; the heartbeats still come.
    holds_reports: AtomicBool,
    /// How many reports the daemon got, and how many were held.
    passed: std::sync::atomic::AtomicUsize,
    held: std::sync::atomic::AtomicUsize,
    last: Mutex<Option<DaemonEnd>>,
}

/// The daemon's end of a link: its socket, and whether its daemon's process
/// ended ([`Runners::daemon_ended`]).
#[derive(Debug)]
struct DaemonEnd {
    socket: TcpStream,
    ended: Arc<AtomicBool>,
}

impl LinkGate {
    fn lets_through(&self, frame: &RunnerFrame) -> bool {
        if frame.body.pointer("/event/event") != Some(&"sessions_probe".into()) {
            return true;
        }
        let holds = self.holds_reports.load(Ordering::SeqCst);
        let count = if holds { &self.held } else { &self.passed };
        count.fetch_add(1, Ordering::SeqCst);
        !holds
    }
}

/// The Runners' `$TMUX_TMPDIR` for a setup under `dir`: `<dir>/tmux`, else,
/// when its sockets (`<it>/tmux-<uid>/pdo-<port>`) would pass the 108 bytes of
/// a Unix socket's path (a deep `TMPDIR`), `/tmp/pdo-tmux-<hash of dir>`.
fn tmux_tmpdir_for(dir: &std::path::Path) -> PathBuf {
    let beside = dir.join("tmux");
    // `/tmux-<uid>/pdo-<port>`: at most 28 bytes more.
    if beside.as_os_str().len() + 28 < 108 {
        return beside;
    }
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    dir.hash(&mut hasher);
    PathBuf::from(format!("/tmp/pdo-tmux-{:016x}", hasher.finish()))
}

impl RunnerSetup {
    pub fn under(dir: &std::path::Path) -> Self {
        Self {
            root: dir.join("runner-root"),
            home: dir.join("runner-home"),
            tmux_tmpdir: tmux_tmpdir_for(dir),
            tmux_cmd: None,
            relaunch_to: None,
            resume_to: None,
            completion_wait_ms: 120_000,
            transcript_ms: 200,
            writer_task: false,
            env: Vec::new(),
            env_remove: Vec::new(),
            args: Vec::new(),
            drained_exit_is_no_loss: false,
            forget_frees_a_place: false,
            relink_signals: false,
            declares_nothing: false,
            says_revision: None,
            fit: None,
            ignores_unfit: false,
            exit_stops_its_sessions: false,
            heartbeat_ms: 200,
            gate: Arc::default(),
        }
    }
}

/// What the provider answers to a new Run (API 0.46).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Answer {
    /// As before: [`RUNNER`] once enabled, else the embedded Runner.
    #[default]
    Runner,
    /// Every Runner is full: the Run waits, unless it holds no place.
    Wait,
    /// Nobody can carry the Run: it is refused with this refusal.
    Refuse(AssignmentRefusal),
    /// The embedded Runner carries it, enabled or not.
    Embedded,
    /// The embedded Runner carries that many Runs, the next ones wait: the
    /// provider counts those it sent there, and frees the place of each one
    /// that ends, as its events say, then signals it.
    EmbeddedPlaces(usize),
}

impl Answer {
    /// The answer named `wait`, `refuse` (with its reason, a default one
    /// otherwise, and its remedy) or anything else for [`Answer::Runner`].
    pub fn named(name: &str, reason: Option<&str>, remedy: Option<&str>) -> Self {
        match name {
            "wait" => Answer::Wait,
            "embedded" => Answer::Embedded,
            "refuse" => {
                let refusal = AssignmentRefusal::new(
                    REFUSAL_CODE,
                    reason.unwrap_or("no test Runner carries this Run"),
                );
                Answer::Refuse(match remedy {
                    Some(remedy) => refusal.with_remedy(remedy),
                    None => refusal,
                })
            }
            _ => Answer::Runner,
        }
    }
}

/// What the provider says of its Capacité.
#[derive(Debug, Clone, Default)]
pub enum Capacity {
    /// Nothing: the status bar shows the sessions.
    #[default]
    Unsaid,
    Gives(RunnerCapacity),
    /// It panics when asked.
    Panics,
}

/// The code of the test extension's refusals.
pub const REFUSAL_CODE: &str = "test_no_runner";

struct Spawned {
    child: Arc<Mutex<Child>>,
    /// The daemon's end of its current link.
    inbound: Arc<dyn FrameSink>,
    cut: Arc<AtomicBool>,
    /// Where the process links: kept, so that once the daemon closed its
    /// link, the process links again there and is accepted by the next
    /// `open_link` of a Runner presumed lost.
    listener: Arc<TcpListener>,
    /// Declared lost while its process lives ([`Runners::presume_lost`]):
    /// the next `open_link` links that process again instead of starting
    /// another.
    presumed_lost: bool,
    /// The connection the process opened again once presumed lost, seen by
    /// the provider ([`RunnerSetup::relink_signals`]): the next `open_link`
    /// takes it.
    relinked: Arc<Mutex<Option<TcpStream>>>,
    /// Stopped for another process of the same Runner: its end is no loss.
    replaced: Arc<AtomicBool>,
}

/// Every Runner process this provider started, known before it links.
#[derive(Default)]
struct Started {
    children: Vec<Arc<Mutex<Child>>>,
    /// The test cleans up ([`Runners::stop_all`]): no Runner starts any more.
    /// Its daemon, still alive, opens the link of a Runner just stopped again.
    over: bool,
}

/// A Run `wait_reason` was asked about, and for whom.
pub type WaitReader = (String, Option<Actor>);

/// The provider's state, shared with the test.
#[derive(Clone, Default)]
pub struct Runners {
    setup: Arc<Mutex<Option<RunnerSetup>>>,
    requests: Arc<Mutex<Vec<AssignmentRequest>>>,
    forgotten: Arc<Mutex<Vec<String>>>,
    spawned: Arc<Mutex<HashMap<RunnerId, Spawned>>>,
    started: Arc<Mutex<Started>>,
    host: Arc<Mutex<Option<Arc<dyn Host>>>>,
    answer: Arc<Mutex<Answer>>,
    /// The Runs that hold a place of the embedded Runner
    /// ([`Answer::EmbeddedPlaces`]).
    embedded: Arc<Mutex<HashSet<String>>>,
    /// Why a waiting Run waits, and to whom it was said.
    wait_reason: Arc<Mutex<Option<WaitReason>>>,
    wait_readers: Arc<Mutex<Vec<WaitReader>>>,
    /// `wait_reason` panics instead of answering.
    wait_panics: Arc<AtomicBool>,
    /// Why the Runners give no Sandbox, if they do not.
    no_sandbox: Arc<Mutex<Option<String>>>,
    drains: Arc<Mutex<Vec<(RunnerId, RunnerDrain)>>>,
    drained: Arc<Mutex<Vec<(RunnerId, DrainReport)>>>,
    lifted: Arc<Mutex<Vec<RunnerId>>>,
    held: Arc<Mutex<Vec<RunnerId>>>,
    opened: Arc<Mutex<Vec<RunnerId>>>,
    /// The tmux sockets of the Runners this provider started (`pdo-<port>`,
    /// their agent API relay's port): a server that exits once its last
    /// session is reaped leaves its socket, and nothing else names it ours.
    sockets: Arc<Mutex<Vec<String>>>,
    capacity: Arc<Mutex<Capacity>>,
}

impl Runners {
    /// What the provider answers from now on to every new Run, and to every
    /// waiting Run asked again.
    pub fn answer(&self, answer: Answer) {
        *self.answer.lock().unwrap() = answer;
    }

    /// What the provider says of its Capacité from now on, signalled to the
    /// core (`Host::runner_capacity_changed`).
    pub fn give_capacity(&self, capacity: Capacity) {
        *self.capacity.lock().unwrap() = capacity;
        if let Some(host) = self.host.lock().unwrap().clone() {
            host.runner_capacity_changed();
        }
    }

    /// What `wait_reason` says of every waiting Run from now on.
    pub fn say_why_it_waits(&self, reason: Option<WaitReason>) {
        *self.wait_reason.lock().unwrap() = reason;
    }

    /// Why the Runners give no Sandbox from now on, `None` when they do.
    pub fn give_no_sandbox(&self, why: Option<&str>) {
        *self.no_sandbox.lock().unwrap() = why.map(String::from);
    }

    /// The Runs `wait_reason` was asked about, and for whom.
    pub fn wait_readers(&self) -> Vec<WaitReader> {
        self.wait_readers.lock().unwrap().clone()
    }

    /// `wait_reason` panics from now on (`true`) instead of answering.
    pub fn panic_saying_why_it_waits(&self, panics: bool) {
        self.wait_panics.store(panics, Ordering::SeqCst);
    }

    /// What `on_event` heard: a Run that ended frees the place it held on the
    /// embedded Runner ([`Answer::EmbeddedPlaces`]).
    pub fn learns(&self, event: &serde_json::Value) {
        const ENDS: [&str; 5] = [
            "run_completed",
            "run_failed",
            "run_halted",
            "run_skipped",
            "run_archived",
        ];
        let (kind, run_id) = (&event["event"]["kind"], &event["event"]["run_id"]);
        let ended = kind.as_str().is_some_and(|kind| ENDS.contains(&kind));
        let frees = ended
            && run_id
                .as_str()
                .is_some_and(|id| self.embedded.lock().unwrap().remove(id));
        if frees {
            self.place_freed();
        }
    }

    /// Signal that a place may have freed (`Host::runner_place_freed`).
    pub fn place_freed(&self) {
        if let Some(host) = self.host.lock().unwrap().clone() {
            host.runner_place_freed();
        }
    }

    /// Assign every Run to [`RUNNER`], started as `setup` says. Its git
    /// clones as [`Runners::clone_as`] says (CORE-441).
    ///
    /// Stops first what the Runners of a test killed outright left
    /// ([`reaper::stop_orphans`]), and the dead sockets of PDO's tmux servers.
    pub fn enable(&self, mut setup: RunnerSetup) {
        reaper::stop_orphans();
        remove_dead_sockets(&user_tmux_tmpdir());
        install_clone_control(&mut setup);
        *self.setup.lock().unwrap() = Some(setup);
    }

    /// Where the next relaunch after a loss goes (CORE-528): `runner`, or
    /// the embedded Runner for `None`, as a provider whose Runner left its
    /// pool. Applies to a provider already started too.
    pub fn relaunch_to(&self, runner: Option<&str>) {
        if let Some(setup) = self.setup.lock().unwrap().as_mut() {
            setup.relaunch_to = runner.map(String::from);
        }
    }

    /// Where the next Reprise of a Run set aside goes (CORE-737): `runner`, or
    /// the Runner it left for `None`. Applies to a provider already started.
    pub fn resume_to(&self, runner: Option<&str>) {
        if let Some(setup) = self.setup.lock().unwrap().as_mut() {
            setup.resume_to = runner.map(String::from);
        }
    }

    /// How the Runner's next clones go (CORE-441): each one first waits
    /// `delay_ms`, then fails saying `fail` (git's words on its stderr) when
    /// there is one. Applies to a Runner already started too, and to a clone
    /// that already waits: `0` releases it.
    pub fn clone_as(&self, delay_ms: u64, fail: Option<&str>) {
        let Some(setup) = self.setup.lock().unwrap().clone() else {
            return;
        };
        let dir = clone_control_dir(&setup);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("delay-ms"), delay_ms.to_string()).unwrap();
        match fail {
            Some(said) => std::fs::write(dir.join("fail"), said).unwrap(),
            None => {
                let _ = std::fs::remove_file(dir.join("fail"));
            }
        }
    }

    /// How the Runner's next session creations go (CORE-506): each one first
    /// waits `delay_ms` (0: at once). Applies to a Runner already started too,
    /// and to a creation that already waits: `0` releases it.
    pub fn launch_as(&self, delay_ms: u64) {
        let Some(setup) = self.setup.lock().unwrap().clone() else {
            return;
        };
        let dir = launch_control_dir(&setup);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("delay-ms"), delay_ms.to_string()).unwrap();
    }

    /// How many session creations ended on the Runner, made or not.
    pub fn launches_ended(&self) -> usize {
        let Some(setup) = self.setup.lock().unwrap().clone() else {
            return 0;
        };
        std::fs::read_to_string(launch_control_dir(&setup).join("ended"))
            .map_or(0, |ended| ended.lines().count())
    }

    /// Every Affectation the core asked, in order.
    pub fn requests(&self) -> Vec<AssignmentRequest> {
        self.requests.lock().unwrap().clone()
    }

    /// Every Run whose Affectation the core told the provider to forget.
    pub fn forgotten(&self) -> Vec<String> {
        self.forgotten.lock().unwrap().clone()
    }

    /// Drop every frame both ways (`true`) or carry them again (`false`).
    /// `false` when this provider never started that Runner.
    pub fn cut(&self, runner: &str, cut: bool) -> bool {
        match self.spawned.lock().unwrap().get(&RunnerId::new(runner)) {
            Some(spawned) => {
                spawned.cut.store(cut, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    /// Declare the Runner lost while its process, its sessions and its
    /// clones live on (`Host::runner_lost`), as a provider whose watchdog
    /// misjudged it: the daemon closes its link, the process links again and
    /// waits to be accepted by the next `open_link` of that Runner.
    /// `false` when this provider never started that Runner.
    pub fn presume_lost(&self, runner: &str) -> bool {
        let watched = match self.spawned.lock().unwrap().get_mut(&RunnerId::new(runner)) {
            Some(spawned) => {
                spawned.presumed_lost = true;
                (
                    spawned.listener.clone(),
                    spawned.child.clone(),
                    spawned.relinked.clone(),
                )
            }
            None => return false,
        };
        if let Some(host) = self.host.lock().unwrap().clone() {
            host.runner_lost(&RunnerId::new(runner), "presumed lost by the test");
        }
        let signals = self
            .setup
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|s| s.relink_signals);
        if signals {
            let (listener, child, relinked) = watched;
            let host = self.host.clone();
            std::thread::spawn(move || {
                // Long enough for a thaw: the process links again once it
                // runs again.
                let Ok(Some(stream)) = accept_stream(&listener, &child, Duration::from_secs(3600))
                else {
                    return;
                };
                *relinked.lock().unwrap() = Some(stream);
                if let Some(host) = host.lock().unwrap().clone() {
                    host.runner_place_freed();
                }
            });
        }
        true
    }

    fn gate(&self) -> Arc<LinkGate> {
        let setup = self.setup.lock().unwrap();
        setup.as_ref().expect("an enabled provider").gate.clone()
    }

    /// Hold back (`true`) or let through every report of the sessions the
    /// Runners send (CORE-737), their heartbeats still coming.
    pub fn hold_reports(&self, held: bool) {
        self.gate().holds_reports.store(held, Ordering::SeqCst);
    }

    /// How many reports of the sessions the daemons got, and how many were
    /// held back.
    pub fn reports(&self) -> (usize, usize) {
        let gate = self.gate();
        (
            gate.passed.load(Ordering::SeqCst),
            gate.held.load(Ordering::SeqCst),
        )
    }

    /// The process of the daemon that held the link of `runner` ended: its
    /// socket closes, the Runner's process, its sessions and its clones live
    /// on, no loss is declared, and the next `open_link` (the next daemon's)
    /// takes the link that process opens again. The daemon, which lives on in
    /// the test's process, is told nothing, not even that its link closed:
    /// what it asked the Runner stays unanswered, as in a dead process.
    pub fn daemon_ended(&self, runner: &str) {
        if let Some(spawned) = self.spawned.lock().unwrap().get_mut(&RunnerId::new(runner)) {
            spawned.presumed_lost = true;
        }
        if let Some(end) = self.gate().last.lock().unwrap().take() {
            // Before the socket closes: its reader ends on it.
            end.ended.store(true, Ordering::SeqCst);
            let _ = end.socket.shutdown(std::net::Shutdown::Both);
        }
    }

    /// Whether the Runner is still presumed lost: its process has not been
    /// linked again yet.
    pub fn is_presumed_lost(&self, runner: &str) -> bool {
        self.spawned
            .lock()
            .unwrap()
            .get(&RunnerId::new(runner))
            .is_some_and(|s| s.presumed_lost)
    }

    /// Kill the Runner's process, as a machine going away.
    pub fn kill(&self, runner: &str) {
        if let Some(spawned) = self.spawned.lock().unwrap().get(&RunnerId::new(runner)) {
            // Until it is gone: its link closes first, and the daemon opening
            // it again meanwhile would replace a process still there, whose
            // loss is then never declared.
            let mut child = spawned.child.lock().unwrap();
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub(super) fn keep_host(&self, host: Arc<dyn Host>) {
        *self.host.lock().unwrap() = Some(host);
    }

    /// The provider, once a test enabled it.
    pub(super) fn provider(&self) -> Option<Arc<dyn RunnerProvider>> {
        Some(Arc::new(Provider(self.clone())))
    }

    /// Ask the core to set `run_id` aside (`Host::set_aside_run`), a node
    /// at work given `turn_delay` to end its turn.
    pub async fn set_aside(
        &self,
        run_id: &str,
        turn_delay: Option<Duration>,
    ) -> Result<(), SetAsideRefusal> {
        let host = self.host.lock().unwrap().clone().expect("the core's Host");
        let request = SetAsideRequest::new(run_id).with_turn_delay(turn_delay);
        host.set_aside_run(request).await
    }

    /// Send the Runner's process its stop signal (`SIGTERM`), as a service
    /// stopping.
    pub fn terminate(&self, runner: &str) {
        if let Some(spawned) = self.spawned.lock().unwrap().get(&RunnerId::new(runner)) {
            let pid = spawned.child.lock().unwrap().id();
            let _ = Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .status();
        }
    }

    /// Whether the Runner's process this provider started still runs.
    pub fn running(&self, runner: &str) -> bool {
        self.spawned
            .lock()
            .unwrap()
            .get(&RunnerId::new(runner))
            .is_some_and(|s| matches!(s.child.lock().unwrap().try_wait(), Ok(None)))
    }

    /// Ask the core to drain `runner` (`Host::drain_runner`).
    pub async fn drain(
        &self,
        runner: &str,
        turn_delay: Duration,
    ) -> Result<DrainReport, DrainRefusal> {
        let host = self.host.lock().unwrap().clone().expect("the core's Host");
        let request = DrainRequest::new(RunnerId::new(runner)).with_turn_delay(turn_delay);
        host.drain_runner(request).await
    }

    /// Ask the core to relaunch a node lost with its Runner
    /// (`Host::relaunch_node`).
    pub async fn relaunch(
        &self,
        run_id: &str,
        node_id: &str,
    ) -> Result<RelaunchMechanism, SetAsideRefusal> {
        let host = self.host.lock().unwrap().clone().expect("the core's Host");
        host.relaunch_node(NodeRelaunch::new(
            run_id,
            node_id,
            "its Runner restarted and stopped the previous sessions",
        ))
        .await
    }

    /// Every Drain the core told the provider of, in order.
    pub fn drains(&self) -> Vec<(RunnerId, RunnerDrain)> {
        self.drains.lock().unwrap().clone()
    }

    /// Every Runner the core told the provider is drained, in order.
    pub fn drained(&self) -> Vec<(RunnerId, DrainReport)> {
        self.drained.lock().unwrap().clone()
    }

    /// Keep `runner` from linking (`true`: its machine is stopped,
    /// `open_link` fails) or let it link again, a new process (`false`).
    pub fn hold(&self, runner: &str, held: bool) {
        let mut list = self.held.lock().unwrap();
        list.retain(|r| r.as_str() != runner);
        if held {
            list.push(RunnerId::new(runner));
        }
    }

    /// Close the link of `runner` and [hold](Self::hold) it, without declaring
    /// it lost: its network is gone, its process and its sessions run on.
    pub fn disconnect(&self, runner: &str) {
        self.hold(runner, true);
        let inbound = self
            .spawned
            .lock()
            .unwrap()
            .get(&RunnerId::new(runner))
            .map(|spawned| spawned.inbound.clone());
        if let Some(inbound) = inbound {
            inbound.closed("disconnected by the test");
        }
    }

    /// How many times the core asked to open a link to `runner`, held or
    /// not.
    pub fn links_asked(&self, runner: &str) -> usize {
        self.opened
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.as_str() == runner)
            .count()
    }

    /// Every Runner whose Drain on its stop signal the core told the
    /// provider is lifted, in order.
    pub fn lifted(&self) -> Vec<RunnerId> {
        self.lifted.lock().unwrap().clone()
    }

    /// The `$TMUX_TMPDIR` of its Runners (`RunnerSetup::tmux_tmpdir`), once
    /// enabled.
    pub fn tmux_tmpdir(&self) -> Option<PathBuf> {
        Some(self.setup.lock().unwrap().clone()?.tmux_tmpdir)
    }

    /// How many sessions of a previous process the Runner `runner` declared
    /// stopped at its last link's opening (`RunnerModeArgs::inherited_sessions_stopped`).
    pub fn declared_inherited(&self, runner: &str) -> Option<u32> {
        let setup = self.setup.lock().unwrap().clone()?;
        std::fs::read_to_string(setup.home.join(format!(".pdo-test-inherited-{runner}")))
            .ok()?
            .trim()
            .parse()
            .ok()
    }

    /// Kill every Runner this provider started, with its process group,
    /// then the tmux servers they leave: a `pdo runner` killed runs its
    /// sessions on, in a server of its own (`pdo-<port>`), that would outlive
    /// the test. Whatever still works under their root goes last. Called on
    /// a panic too ([`Runners::guard`]): a lock a panic poisoned is taken
    /// anyway.
    pub fn stop_all(&self) {
        let children = {
            let mut started = self.started.lock().unwrap_or_else(|e| e.into_inner());
            started.over = true;
            std::mem::take(&mut started.children)
        };
        for child in children {
            stop_child(&mut child.lock().unwrap_or_else(|e| e.into_inner()));
        }
        let setup = self.setup.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some(setup) = setup else {
            return;
        };
        stop_tmux_servers_under(&setup.tmux_tmpdir, &setup.root);
        reaper::kill_under(&setup.root);
        let sockets = self
            .sockets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        remove_sockets_once_dead(&setup.tmux_tmpdir, &sockets);
    }

    /// A guard that [stops](Runners::stop_all) every Runner of this provider
    /// when it goes, on a panic as on a pass: for a test that holds its
    /// Runners outside a fixture.
    pub fn guard(&self) -> RunnersGuard {
        RunnersGuard(self.clone())
    }
}

/// Kill a Runner's process with its group, and reap it. Its group only
/// while it runs: once reaped, its pid may name another group since.
fn stop_child(child: &mut Child) {
    if matches!(child.try_wait(), Ok(None)) {
        reaper::kill_group(child.id());
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Stops the Runners of a provider when dropped ([`Runners::guard`]).
pub struct RunnersGuard(Runners);

impl Drop for RunnersGuard {
    fn drop(&mut self) {
        self.0.stop_all();
    }
}

/// How old a dead socket is before it is removed: a server that just bound
/// its socket listens a moment later.
const DEAD_SOCKET_AGE: Duration = Duration::from_secs(2);

/// The tmux socket folders (`tmux-*`) under `tmux_tmpdir`, a
/// `$TMUX_TMPDIR`. This module is an example's too, where the tests'
/// `common` is not.
fn socket_dirs_under(tmux_tmpdir: &std::path::Path) -> Vec<PathBuf> {
    std::fs::read_dir(tmux_tmpdir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|dir| dir.file_name().to_string_lossy().starts_with("tmux-"))
        .map(|dir| dir.path())
        .collect()
}

/// The user's `$TMUX_TMPDIR` (`${TMUX_TMPDIR:-/tmp}`), where the Runners of
/// tests before their own `$TMUX_TMPDIR` left their sockets.
fn user_tmux_tmpdir() -> PathBuf {
    std::env::var_os("TMUX_TMPDIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

/// The sockets of PDO's tmux servers (`pdo-*`) under `tmux_tmpdir`.
pub fn pdo_sockets_under(tmux_tmpdir: &std::path::Path) -> Vec<PathBuf> {
    socket_dirs_under(tmux_tmpdir)
        .into_iter()
        .flat_map(|dir| std::fs::read_dir(dir).into_iter().flatten().flatten())
        .filter(|socket| socket.file_name().to_string_lossy().starts_with("pdo-"))
        .map(|socket| socket.path())
        .collect()
}

/// Whether no server listens on `socket` any more: a connection refused to
/// a socket (a file that is no socket refuses too, and is not ours to judge).
fn dead_socket(socket: &std::path::Path) -> bool {
    use std::os::unix::fs::FileTypeExt;
    let is_socket =
        std::fs::symlink_metadata(socket).is_ok_and(|meta| meta.file_type().is_socket());
    is_socket
        && matches!(
            std::os::unix::net::UnixStream::connect(socket),
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused
        )
}

/// Remove the sockets of PDO's tmux servers under `tmux_tmpdir` no server
/// listens on, left at least [`DEAD_SOCKET_AGE`] ago.
fn remove_dead_sockets(tmux_tmpdir: &std::path::Path) {
    for socket in pdo_sockets_under(tmux_tmpdir) {
        let old = std::fs::symlink_metadata(&socket)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age >= DEAD_SOCKET_AGE);
        if old && dead_socket(&socket) {
            let _ = std::fs::remove_file(&socket);
        }
    }
}

/// Remove the sockets named `names` in every tmux socket folder under
/// `tmux_tmpdir` once no
/// server listens on them, however recent: the servers of a provider's
/// Runners, stopped (or killed) a moment ago. A server still listening after
/// two seconds keeps its socket, and so does a socket bound since this call
/// (another test's Runner on the same port, not listening yet).
fn remove_sockets_once_dead(tmux_tmpdir: &std::path::Path, names: &[String]) {
    let since = std::time::SystemTime::now();
    let bound_before = |socket: &std::path::Path| {
        std::fs::symlink_metadata(socket)
            .and_then(|meta| meta.modified())
            .is_ok_and(|at| at <= since)
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    let mut left: Vec<PathBuf> = socket_dirs_under(tmux_tmpdir)
        .iter()
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .collect();
    loop {
        left.retain(|socket| {
            if !bound_before(socket) {
                return false;
            }
            if dead_socket(socket) {
                let _ = std::fs::remove_file(socket);
            }
            std::fs::symlink_metadata(socket).is_ok()
        });
        if left.is_empty() || std::time::Instant::now() > deadline {
            return;
        }
        // blocking: the teardown, once the daemon has nothing left to do
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Stop every PDO tmux server (`pdo-*`) under `tmux_tmpdir` (the Runners'
/// `$TMUX_TMPDIR`) whose sessions all work under `root`, as a `pdo runner`
/// finds what a previous one left (ADR-0133): the servers of this provider's
/// Runners only, never the user's (a live Runner's, a daemon's, another
/// test's), which listen elsewhere. A server with a session elsewhere only
/// loses those under `root`. The dead sockets go too
/// ([`remove_dead_sockets`]). Best-effort.
fn stop_tmux_servers_under(tmux_tmpdir: &std::path::Path, root: &std::path::Path) {
    for (path, sessions) in pdo_tmux_servers_under(tmux_tmpdir, root) {
        if sessions.iter().all(|(_, ours)| *ours) {
            run_tmux(&path, &["kill-server"]);
            let _ = std::fs::remove_file(&path);
        } else {
            for (name, _) in sessions.iter().filter(|(_, ours)| *ours) {
                run_tmux(&path, &["kill-session", "-t", name]);
            }
        }
    }
    remove_dead_sockets(tmux_tmpdir);
}

/// The live sessions of the PDO tmux servers under `tmux_tmpdir` (the
/// Runners' `$TMUX_TMPDIR`) that work under `root` (those of this provider's
/// Runners).
pub fn sessions_under(tmux_tmpdir: &std::path::Path, root: &std::path::Path) -> Vec<String> {
    pdo_tmux_servers_under(tmux_tmpdir, root)
        .into_iter()
        .flat_map(|(_, sessions)| sessions)
        .filter(|(_, ours)| *ours)
        .map(|(name, _)| name)
        .collect()
}

/// Every live PDO tmux server (`pdo-*`) under `tmux_tmpdir` with a session
/// under `root`, and each of its sessions with whether it works under `root`.
fn pdo_tmux_servers_under(
    tmux_tmpdir: &std::path::Path,
    root: &std::path::Path,
) -> Vec<(PathBuf, Vec<(String, bool)>)> {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut servers = Vec::new();
    for path in pdo_sockets_under(tmux_tmpdir) {
        // A socket left by a server gone refuses at once: no tmux to run,
        // only a file [`stop_tmux_servers_under`] removes.
        if std::os::unix::net::UnixStream::connect(&path).is_err() {
            continue;
        }
        let Some(listed) = run_tmux(
            &path,
            &["list-sessions", "-F", "#{session_name}\t#{session_path}"],
        ) else {
            continue;
        };
        let sessions: Vec<(String, bool)> = listed
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .map(|(name, dir)| {
                (
                    name.to_string(),
                    std::path::Path::new(dir).starts_with(&root),
                )
            })
            .collect();
        if sessions.iter().any(|(_, ours)| *ours) {
            servers.push((path, sessions));
        }
    }
    servers
}

/// `tmux args` on the server of socket `path`: its output, `None` when it
/// failed.
fn run_tmux(path: &std::path::Path, args: &[&str]) -> Option<String> {
    Command::new("tmux")
        .env_remove("TMUX")
        .arg("-u")
        .arg("-S")
        .arg(path)
        .args(args)
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
}

impl Runners {
    /// The link of `runner` again, when it was presumed lost and its process
    /// still runs: that process links again on its listener.
    fn link_again(
        &self,
        runner: &RunnerId,
        setup: &RunnerSetup,
        inbound: Arc<dyn FrameSink>,
    ) -> Result<Option<Box<dyn FrameLink>>, String> {
        let mut spawned = self.spawned.lock().unwrap();
        let Some(live) = spawned.get_mut(runner) else {
            return Ok(None);
        };
        if !live.presumed_lost || !matches!(live.child.lock().unwrap().try_wait(), Ok(None)) {
            return Ok(None);
        }
        // Seen linking again by the provider, or linking again now: a
        // process that does not (frozen) is not reached, and lives on.
        let stream = match live.relinked.lock().unwrap().take() {
            Some(stream) => stream,
            None => match accept_stream(&live.listener, &live.child, Duration::from_secs(5))? {
                Some(stream) => stream,
                None => return Err("the Runner presumed lost has not linked again".into()),
            },
        };
        live.presumed_lost = false;
        live.inbound = inbound.clone();
        live.cut = Arc::new(AtomicBool::new(false));
        link_over(stream, setup, inbound, live.cut.clone()).map(Some)
    }
}

/// The connection the Runner's process opens on `listener` within `wait`;
/// `None` when it does not, `Err` when the process exited.
fn accept_stream(
    listener: &TcpListener,
    child: &Mutex<Child>,
    wait: Duration,
) -> Result<Option<TcpStream>, String> {
    let deadline = std::time::Instant::now() + wait;
    loop {
        match listener.accept() {
            Ok((stream, _)) => return Ok(Some(stream)),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if std::time::Instant::now() > deadline {
                    return Ok(None);
                }
                if !matches!(child.lock().unwrap().try_wait(), Ok(None)) {
                    return Err("the Runner process exited before connecting".into());
                }
                // blocking: the provider's side: a thread of its own, or the core's sync
                // call that opens a link, which blocks its caller as long anyway
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// The link over a connection the Runner's process opened.
fn link_over(
    stream: TcpStream,
    setup: &RunnerSetup,
    inbound: Arc<dyn FrameSink>,
    cut: Arc<AtomicBool>,
) -> Result<Box<dyn FrameLink>, String> {
    stream.set_nonblocking(false).map_err(|e| e.to_string())?;
    let older = Older {
        declares_nothing: setup.declares_nothing,
        says_revision: setup.says_revision,
    };
    let socket = stream.try_clone().map_err(|e| e.to_string())?;
    let link = TcpLink::over(stream, inbound, cut, older, setup.gate.clone())?;
    let ended = link.ended.clone();
    *setup.gate.last.lock().unwrap() = Some(DaemonEnd { socket, ended });
    Ok(if setup.writer_task {
        Box::new(TaskLink::over(link)?)
    } else {
        Box::new(link)
    })
}

/// The link the Runner's process opens on `listener`, once accepted.
fn accept_link(
    listener: &TcpListener,
    child: &Mutex<Child>,
    setup: &RunnerSetup,
    inbound: Arc<dyn FrameSink>,
    cut: Arc<AtomicBool>,
) -> Result<Box<dyn FrameLink>, String> {
    let linked = match accept_stream(listener, child, Duration::from_secs(60)) {
        Ok(Some(stream)) => link_over(stream, setup, inbound, cut),
        Ok(None) => Err("the Runner process never connected".into()),
        Err(e) => Err(e),
    };
    if linked.is_err() {
        // Never linked, never kept: stopped here, with its group.
        stop_child(&mut child.lock().unwrap());
    }
    linked
}

struct Provider(Runners);

impl RunnerProvider for Provider {
    fn capacity(&self) -> Option<RunnerCapacity> {
        // Read before the match: a panic must not poison the lock.
        let said = self.0.capacity.lock().unwrap().clone();
        match said {
            Capacity::Unsaid => None,
            Capacity::Gives(capacity) => Some(capacity),
            Capacity::Panics => panic!("the test provider panics giving its capacity"),
        }
    }

    fn assign(&self, request: &AssignmentRequest) -> Assignment {
        self.0.requests.lock().unwrap().push(request.clone());
        match self.0.answer.lock().unwrap().clone() {
            Answer::Runner => {}
            // Holding no place, a full Runner takes it.
            Answer::Wait if request.holds_no_place => {}
            Answer::EmbeddedPlaces(_) if request.holds_no_place => return Assignment::Embedded,
            Answer::Wait => return Assignment::Wait,
            Answer::Refuse(refusal) => return Assignment::Refused(refusal),
            Answer::Embedded => return Assignment::Embedded,
            Answer::EmbeddedPlaces(places) => {
                let mut held = self.0.embedded.lock().unwrap();
                if !held.contains(&request.run_id) && held.len() >= places {
                    return Assignment::Wait;
                }
                held.insert(request.run_id.clone());
                return Assignment::Embedded;
            }
        }
        let setup = self.0.setup.lock().unwrap().clone();
        match setup {
            None => Assignment::Embedded,
            Some(setup) if request.previous_runner.is_some() => Assignment::Runner(
                setup
                    .resume_to
                    .map(RunnerId::new)
                    .or_else(|| request.previous_runner.clone())
                    .expect("a previous Runner"),
            ),
            Some(setup) if request.relaunch_of.is_some() => match setup.relaunch_to {
                Some(runner) => Assignment::Runner(RunnerId::new(runner)),
                None => Assignment::Embedded,
            },
            // [`RUNNER`] cannot carry it: another one, or it waits.
            Some(setup)
                if !setup.ignores_unfit
                    && request.unfit.iter().any(|u| u.runner.as_str() == RUNNER) =>
            {
                match setup.fit {
                    Some(fit) => Assignment::Runner(RunnerId::new(fit)),
                    None => Assignment::Wait,
                }
            }
            Some(_) => Assignment::Runner(RunnerId::new(RUNNER)),
        }
    }

    fn open_link(
        &self,
        runner: &RunnerId,
        inbound: Arc<dyn FrameSink>,
    ) -> Result<Box<dyn FrameLink>, String> {
        let mut setup = self
            .0
            .setup
            .lock()
            .unwrap()
            .clone()
            .ok_or("the test extension provides no Runner")?;
        if setup.fit.as_deref() == Some(runner.as_str()) {
            setup.says_revision = None;
        }
        self.0.opened.lock().unwrap().push(runner.clone());
        if self.0.held.lock().unwrap().contains(runner) {
            return Err(format!("Runner {runner} is not connected"));
        }
        // A Runner presumed lost whose process still runs is linked again;
        // else started.
        if let Some(link) = self.0.link_again(runner, &setup, inbound.clone())? {
            return Ok(link);
        }
        // The daemon may have opened the link again between the end of a process and the loss said
        // of it: that start still runs. Left alone, it would stop all that runs on the root it
        // shares with the next one.
        if let Some(former) = self.0.spawned.lock().unwrap().get(runner) {
            let mut child = former.child.lock().unwrap();
            if matches!(child.try_wait(), Ok(None)) {
                former.replaced.store(true, Ordering::SeqCst);
                stop_child(&mut child);
            }
        }
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let mut args = vec![
            "--connect".to_string(),
            addr.to_string(),
            "--root".to_string(),
            setup
                .root
                .join(runner.as_str())
                .to_string_lossy()
                .to_string(),
            "--name".to_string(),
            runner.to_string(),
            "--heartbeat-ms".to_string(),
            setup.heartbeat_ms.to_string(),
            "--resend-ms".to_string(),
            "500".to_string(),
            "--reconnect-ms".to_string(),
            "1000".to_string(),
            "--transcript-ms".to_string(),
            setup.transcript_ms.to_string(),
            "--completion-wait-ms".to_string(),
            setup.completion_wait_ms.to_string(),
            "--disk-measure-ms".to_string(),
            "500".to_string(),
        ];
        if let Some(tail) = &setup.tmux_cmd {
            args.push("--tmux-cmd".to_string());
            args.push(tail.clone());
        }
        args.extend(setup.args.iter().cloned());
        std::fs::create_dir_all(&setup.home).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&setup.tmux_tmpdir).map_err(|e| e.to_string())?;
        // The Runner's machine has its git identity, as a developer's has: a
        // HOME that has one (the demo daemon's) keeps it.
        let gitconfig = setup.home.join(".gitconfig");
        if !gitconfig.exists() {
            std::fs::write(
                gitconfig,
                "[user]\n\temail = runner@example.com\n\tname = Runner\n[commit]\n\tgpgsign = false\n",
            )
            .map_err(|e| e.to_string())?;
        }
        let mut cmd = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
        cmd.args([
            "--exact",
            "test_extension::runners::runner_child",
            "--ignored",
            "--nocapture",
        ]);
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("PDO_") {
                cmd.env_remove(key);
            }
        }
        for key in &setup.env_remove {
            cmd.env_remove(key);
        }
        cmd.envs(setup.env.iter().cloned());
        // Its own process group, stopped whole; its owner named, so that
        // the Runners of a test killed outright are found and stopped.
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        cmd.env(ARGS_ENV, args.join("\x1f"))
            .env(reaper::OWNER_ENV, reaper::owner_tag())
            .current_dir(&setup.home)
            .env("HOME", &setup.home)
            .env("TMUX_TMPDIR", &setup.tmux_tmpdir)
            .env("RUST_LOG", "info")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        let child = {
            let mut started = self.0.started.lock().unwrap();
            if started.over {
                return Err("the test is over: no Runner starts any more".into());
            }
            let child = Arc::new(Mutex::new(cmd.spawn().map_err(|e| e.to_string())?));
            started.children.push(child.clone());
            child
        };

        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let listener = Arc::new(listener);
        let cut = Arc::new(AtomicBool::new(false));
        let link = accept_link(&listener, &child, &setup, inbound.clone(), cut.clone())?;
        // Linked: it listens for its agents already, on the port that names
        // its tmux server.
        let pid = child.lock().unwrap().id();
        self.0.sockets.lock().unwrap().extend(
            reaper::listening_ports(pid)
                .into_iter()
                .map(pdo_session::domain::names::tmux_socket_name),
        );

        // The process gone: the link closes, the Runner is declared lost
        // (but a drained one, by a provider a Drain empties).
        let (watched, host, name) = (child.clone(), self.0.host.clone(), runner.clone());
        let linked = inbound.clone();
        let (drained, quiet) = (self.0.drained.clone(), setup.drained_exit_is_no_loss);
        let machine = setup
            .exit_stops_its_sessions
            .then(|| (setup.tmux_tmpdir.clone(), setup.root.join(runner.as_str())));
        let replaced = Arc::new(AtomicBool::new(false));
        let was_replaced = replaced.clone();
        std::thread::spawn(move || loop {
            // blocking: a thread of its own watches the Runner process
            std::thread::sleep(Duration::from_millis(100));
            let exited = !matches!(watched.lock().unwrap().try_wait(), Ok(None));
            if exited {
                if was_replaced.load(Ordering::SeqCst) {
                    return;
                }
                inbound.closed("the Runner process exited");
                let emptied = quiet && drained.lock().unwrap().iter().any(|(r, _)| *r == name);
                if emptied {
                    return;
                }
                if let Some((tmux_tmpdir, root)) = &machine {
                    stop_tmux_servers_under(tmux_tmpdir, root);
                }
                if let Some(host) = host.lock().unwrap().clone() {
                    host.runner_lost(&name, "its process exited");
                }
                return;
            }
        });
        self.0.spawned.lock().unwrap().insert(
            runner.clone(),
            Spawned {
                child,
                inbound: linked,
                cut,
                listener,
                presumed_lost: false,
                relinked: Arc::default(),
                replaced,
            },
        );
        Ok(link)
    }

    fn runner_name(&self, runner: &RunnerId) -> String {
        if runner.as_str() == RUNNER {
            RUNNER_NAME.to_string()
        } else {
            runner.to_string()
        }
    }

    fn wait_reason(&self, run_id: &str, reader: Option<&Actor>) -> Option<WaitReason> {
        self.0
            .wait_readers
            .lock()
            .unwrap()
            .push((run_id.to_string(), reader.cloned()));
        if self.0.wait_panics.load(Ordering::SeqCst) {
            panic!("the test provider panics saying why a Run waits");
        }
        self.0.wait_reason.lock().unwrap().clone()
    }

    fn no_sandbox(&self) -> Option<String> {
        self.0.no_sandbox.lock().unwrap().clone()
    }

    fn embedded_takes_runs(&self) -> bool {
        self.0.no_sandbox.lock().unwrap().is_none()
    }

    fn forget(&self, run_id: &str) {
        self.0.forgotten.lock().unwrap().push(run_id.to_string());
        let frees = self
            .0
            .setup
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|s| s.forget_frees_a_place);
        if frees {
            self.0.place_freed();
        }
    }

    fn runner_draining(&self, runner: &RunnerId, drain: &RunnerDrain) {
        self.0
            .drains
            .lock()
            .unwrap()
            .push((runner.clone(), drain.clone()));
    }

    fn runner_drained(&self, runner: &RunnerId, report: &DrainReport) {
        self.0
            .drained
            .lock()
            .unwrap()
            .push((runner.clone(), report.clone()));
    }

    fn runner_drain_lifted(&self, runner: &RunnerId) {
        self.0.lifted.lock().unwrap().push(runner.clone());
    }
}

/// Where the Runner's git reads how its clones go: under its `$HOME`.
fn clone_control_dir(setup: &RunnerSetup) -> PathBuf {
    setup.home.join(".pdo-test-clone")
}

/// Where the Runner's tmux reads how its session creations go: under its
/// `$HOME`.
fn launch_control_dir(setup: &RunnerSetup) -> PathBuf {
    setup.home.join(".pdo-test-launch")
}

/// A `git` first on the Runner's `PATH` that, for a clone, waits and fails as
/// [`Runners::clone_as`] says, then runs the real git; and a `tmux` that, for
/// a `new-session`, waits as [`Runners::launch_as`] says, then runs the real
/// tmux.
fn install_clone_control(setup: &mut RunnerSetup) {
    let bin = setup.home.join(".pdo-test-bin");
    let real = which("git");
    if std::fs::create_dir_all(&bin).is_err() || real.is_none() {
        return;
    }
    if let Some(tmux) = which("tmux") {
        let script = format!(
            "#!/usr/bin/env bash
             for arg in \"$@\"; do
               if [ \"$arg\" = new-session ]; then
                 ctl=\"$HOME/.pdo-test-launch\"
                 {WAIT_DELAY}
                 \"{tmux}\" \"$@\"
                 code=$?
                 echo >> \"$ctl/ended\"
                 exit $code
               fi
             done
             exec \"{tmux}\" \"$@\"
",
            tmux = tmux.display()
        );
        install_shim(&bin.join("tmux"), &script);
    }
    let script = format!(
        "#!/usr/bin/env bash
         for arg in \"$@\"; do
           if [ \"$arg\" = clone ]; then
             ctl=\"$HOME/.pdo-test-clone\"
             {WAIT_DELAY}
             if [ -f \"$ctl/fail\" ]; then cat \"$ctl/fail\" >&2; echo >&2; exit 128; fi
             break
           fi
         done
         exec {} \"$@\"
",
        real.unwrap().display()
    );
    if !install_shim(&bin.join("git"), &script) {
        return;
    }
    let inherited = std::env::var("PATH").unwrap_or_default();
    match setup.env.iter_mut().find(|(key, _)| key == "PATH") {
        Some((_, path)) => *path = format!("{}:{path}", bin.display()),
        None => setup
            .env
            .push(("PATH".into(), format!("{}:{inherited}", bin.display()))),
    }
}

/// Wait the milliseconds `$ctl/delay-ms` says, read again all along: a test
/// that writes `0` releases what already waits.
const WAIT_DELAY: &str = "mkdir -p \"$ctl\"; waited=0
     while [ -f \"$ctl/delay-ms\" ]; do
       ms=$(cat \"$ctl/delay-ms\")
       if [ -n \"$ms\" ] && [ \"$waited\" -ge \"$ms\" ]; then break; fi
       sleep 0.05; waited=$((waited + 50))
     done";

/// Write the executable `script` at `path`: whether it was.
fn install_shim(path: &std::path::Path, script: &str) -> bool {
    if std::fs::write(path, script).is_err() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
    }
    true
}

/// The real `binary` on the test's `PATH`.
fn which(binary: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join(binary))
            .find(|found| found.is_file())
    })
}

/// `PUT /ext/test/runners` sets what the provider answers; `POST
/// /ext/test/runners/place-freed` signals a place; `PUT
/// /ext/test/runners/clone {"delay_ms": n, "fail": "…"|null}` sets how the
/// Runner's next clones go (CORE-441); `PUT /ext/test/runners/launch
/// {"delay_ms": n}` how long its next session creations wait (CORE-506);
/// `PUT /ext/test/runners/relaunch {"resume_to": "test-runner-b"|null}` where
/// the next Reprise of a Run set aside goes (`null`: the Runner it left);
/// `PUT /ext/test/runners/relaunch {"to": "test-runner-b"|null}` where the
/// next relaunch after a loss goes (CORE-528); `POST
/// /ext/test/runners/relaunch-node {"run_id", "node_id"}` relaunches a lost
/// node as its provider (CORE-732); `PUT /ext/test/runners/capacity`
/// what it says of its Capacité; `PUT /ext/test/runners/wait-reason` why a
/// waiting Run waits.
pub(super) fn routes(runners: Runners) -> Router {
    let capacity = runners.clone();
    let waits = runners.clone();
    let sandboxes = runners.clone();
    let launches = runners.clone();
    let signal = runners.clone();
    let journal = runners.clone();
    let clones = runners.clone();
    let aside = runners.clone();
    let relaunch = runners.clone();
    let resume = runners.clone();
    let provider = runners.clone();
    Router::new()
        .route(
            "/runners/set-aside",
            post(move |Json(body): Json<serde_json::Value>| {
                let aside = aside.clone();
                async move {
                    let run_id = body["run_id"].as_str().unwrap_or_default().to_string();
                    let delay = body["turn_delay_ms"].as_u64().map(Duration::from_millis);
                    Json(match aside.set_aside(&run_id, delay).await {
                        Ok(()) => serde_json::json!({ "ok": true }),
                        Err(refusal) => serde_json::json!({
                            "error": refusal.code,
                            "message": refusal.reason,
                            "node_id": refusal.node_id,
                        }),
                    })
                }
            }),
        )
        .route(
            "/runners/clone",
            put(move |Json(body): Json<serde_json::Value>| {
                clones.clone_as(
                    body["delay_ms"].as_u64().unwrap_or_default(),
                    body["fail"].as_str(),
                );
                async move { Json(body) }
            }),
        )
        .route(
            "/runners/launch",
            put(move |Json(body): Json<serde_json::Value>| {
                launches.launch_as(body["delay_ms"].as_u64().unwrap_or_default());
                async move { Json(body) }
            }),
        )
        .route(
            "/runners/requests",
            get(move || {
                let asked: Vec<serde_json::Value> = journal
                    .requests()
                    .into_iter()
                    .map(|r| {
                        serde_json::json!({
                            "run_id": r.run_id,
                            "harness": r.harness,
                            "harnesses": r.harnesses,
                            "harness_nodes": r.harness_nodes,
                            "node_models": r.node_models,
                            "waiting": r.waiting,
                            "sandboxed": r.sandboxed,
                            "embedded_excluded": r.embedded_excluded,
                            "without_repository": r.without_repository,
                            "unfit": r.unfit.iter()
                                .map(|u| serde_json::json!({ "runner": u.runner.0, "why": u.why }))
                                .collect::<Vec<_>>(),
                            "relaunch_of": r.relaunch_of.map(|id| id.0),
                            "previous_runner": r.previous_runner.map(|id| id.0),
                            "actor": r.actor,
                        })
                    })
                    .collect();
                async move { Json(asked) }
            }),
        )
        .route(
            "/runners",
            put(move |Json(body): Json<serde_json::Value>| {
                runners.answer(Answer::named(
                    body["answer"].as_str().unwrap_or_default(),
                    body["reason"].as_str(),
                    body["remedy"].as_str(),
                ));
                async move { Json(body) }
            }),
        )
        .route(
            "/runners/relaunch",
            put(move |Json(body): Json<serde_json::Value>| {
                let resume_to = body.get("resume_to");
                if let Some(to) = resume_to {
                    relaunch.resume_to(to.as_str());
                }
                // Alone, `resume_to` leaves where a relaunch goes.
                if resume_to.is_none() || body.get("to").is_some() {
                    relaunch.relaunch_to(body["to"].as_str());
                }
                async move { Json(body) }
            }),
        )
        .route(
            "/runners/resume",
            put(move |Json(body): Json<serde_json::Value>| {
                resume.resume_to(body["to"].as_str());
                async move { Json(body) }
            }),
        )
        .route(
            "/runners/relaunch-node",
            post(move |Json(body): Json<serde_json::Value>| {
                let provider = provider.clone();
                async move {
                    let named = |key: &str| body[key].as_str().unwrap_or_default().to_string();
                    let (run_id, node_id) = (named("run_id"), named("node_id"));
                    Json(match provider.relaunch(&run_id, &node_id).await {
                        Ok(mechanism) => serde_json::json!({
                            "ok": true,
                            "mechanism": format!("{mechanism:?}"),
                        }),
                        Err(refusal) => serde_json::json!({
                            "error": refusal.code,
                            "message": refusal.reason,
                            "node_id": refusal.node_id,
                        }),
                    })
                }
            }),
        )
        .route(
            "/runners/capacity",
            put(move |Json(body): Json<serde_json::Value>| {
                let said = if body.is_null() {
                    Ok(Capacity::Unsaid)
                } else if body["panic"] == true {
                    Ok(Capacity::Panics)
                } else {
                    serde_json::from_value::<RunnerCapacity>(body.clone()).map(Capacity::Gives)
                };
                let answer = match said {
                    Ok(said) => {
                        capacity.give_capacity(said);
                        (StatusCode::OK, Json(body))
                    }
                    Err(e) => (
                        StatusCode::BAD_REQUEST,
                        Json(serde_json::json!({ "error": e.to_string() })),
                    ),
                };
                async move { answer }
            }),
        )
        .route(
            "/runners/wait-reason",
            put(move |Json(body): Json<serde_json::Value>| {
                let said = if body.is_null() {
                    Ok((false, None))
                } else if body["panic"] == true {
                    Ok((true, None))
                } else {
                    serde_json::from_value::<WaitReason>(body.clone()).map(|r| (false, Some(r)))
                };
                let answer = match said {
                    Ok((panics, reason)) => {
                        waits.panic_saying_why_it_waits(panics);
                        waits.say_why_it_waits(reason);
                        (StatusCode::OK, Json(body))
                    }
                    Err(e) => (
                        StatusCode::BAD_REQUEST,
                        Json(serde_json::json!({ "error": e.to_string() })),
                    ),
                };
                async move { answer }
            }),
        )
        .route(
            "/runners/no-sandbox",
            put(move |Json(body): Json<serde_json::Value>| {
                sandboxes.give_no_sandbox(body["why"].as_str());
                async move { Json(body) }
            }),
        )
        .route(
            "/runners/place-freed",
            post(move || {
                signal.place_freed();
                async move { Json(serde_json::json!({ "signalled": true })) }
            }),
        )
}

/// A link that writes from a task of the daemon's tokio runtime: `send` only
/// queues the frame and wakes the task.
struct TaskLink {
    queue: tokio::sync::mpsc::UnboundedSender<RunnerFrame>,
    inner: Arc<TcpLink>,
}

impl TaskLink {
    fn over(link: TcpLink) -> Result<Self, String> {
        let runtime = tokio::runtime::Handle::try_current()
            .map_err(|_| "no tokio runtime to write from".to_string())?;
        let inner = Arc::new(link);
        let (queue, mut frames) = tokio::sync::mpsc::unbounded_channel::<RunnerFrame>();
        let writer = inner.clone();
        runtime.spawn(async move {
            while let Some(frame) = frames.recv().await {
                if writer.send(frame).is_err() {
                    return;
                }
            }
        });
        Ok(Self { queue, inner })
    }
}

impl FrameLink for TaskLink {
    fn send(&self, frame: RunnerFrame) -> Result<(), LinkDown> {
        self.queue
            .send(frame)
            .map_err(|_| LinkDown("the writer task stopped".into()))
    }

    fn close(&self) {
        self.inner.close();
    }
}

/// What an older Runner's `Welcome` lacks, rewritten on the way in.
#[derive(Clone, Copy)]
struct Older {
    /// The sessions it declares are dropped.
    declares_nothing: bool,
    /// It says this revision.
    says_revision: Option<u32>,
}

/// The first revision whose Runner declares the versions of its harnesses.
const HARNESS_VERSIONS_REVISION: u64 = 10;

impl Older {
    /// Whether the frame reaches the daemon: a Runner of a revision that
    /// declares no harness versions sends none.
    fn keeps(&self, frame: &RunnerFrame) -> bool {
        !(self.below_harness_versions()
            && frame.body.pointer("/event/event") == Some(&"harness_versions".into()))
    }

    fn below_harness_versions(&self) -> bool {
        self.says_revision
            .is_some_and(|r| u64::from(r) < HARNESS_VERSIONS_REVISION)
    }

    fn rewrite(&self, frame: &mut RunnerFrame) {
        let Some(fields) = frame
            .body
            .pointer_mut("/reply/value")
            .and_then(|value| value.as_object_mut())
        else {
            return;
        };
        if self.declares_nothing {
            fields.remove("sessions");
        }
        let welcome = fields.contains_key("protocol") && fields.contains_key("runner");
        if let (Some(revision), true) = (self.says_revision, welcome) {
            fields.insert("revision".into(), revision.into());
        }
        if welcome && self.below_harness_versions() {
            fields.remove("harnesses");
        }
    }
}

/// One end of a link over a TCP socket: one JSON frame per line.
struct TcpLink {
    writer: Mutex<TcpStream>,
    cut: Arc<AtomicBool>,
    /// Its process is no more: nothing reaches it, nothing leaves it.
    ended: Arc<AtomicBool>,
}

impl TcpLink {
    /// `older`: what an older Runner's `Welcome` lacks.
    fn over(
        stream: TcpStream,
        inbound: Arc<dyn FrameSink>,
        cut: Arc<AtomicBool>,
        older: Older,
        gate: Arc<LinkGate>,
    ) -> Result<Self, String> {
        let reader = stream.try_clone().map_err(|e| e.to_string())?;
        let cut_in = cut.clone();
        let ended = Arc::new(AtomicBool::new(false));
        let ended_in = ended.clone();
        let shut = stream.try_clone().map_err(|e| e.to_string())?;
        std::thread::spawn(move || {
            for line in BufReader::new(reader).lines() {
                let Ok(line) = line else { break };
                if line.len() as u64 > MAX_FRAME_BYTES {
                    // As a WebSocket transport does: a frame too large breaks
                    // the whole link (CORE-504).
                    let _ = shut.shutdown(std::net::Shutdown::Both);
                    inbound.closed(&format!(
                        "Space limit exceeded: Message too long: {} > {MAX_FRAME_BYTES}",
                        line.len()
                    ));
                    return;
                }
                if cut_in.load(Ordering::SeqCst) || ended_in.load(Ordering::SeqCst) {
                    continue;
                }
                if let Ok(mut frame) = serde_json::from_str::<RunnerFrame>(&line) {
                    if !older.keeps(&frame) || !gate.lets_through(&frame) {
                        continue;
                    }
                    older.rewrite(&mut frame);
                    inbound.frame(frame);
                }
            }
            if !ended_in.load(Ordering::SeqCst) {
                inbound.closed("the socket closed");
            }
        });
        Ok(Self {
            writer: Mutex::new(stream),
            cut,
            ended,
        })
    }
}

impl FrameLink for TcpLink {
    fn send(&self, frame: RunnerFrame) -> Result<(), LinkDown> {
        if self.cut.load(Ordering::SeqCst) || self.ended.load(Ordering::SeqCst) {
            return Ok(());
        }
        let mut line = serde_json::to_string(&frame).map_err(|e| LinkDown(e.to_string()))?;
        line.push('\n');
        self.writer
            .lock()
            .unwrap()
            .write_all(line.as_bytes())
            .map_err(|e| LinkDown(e.to_string()))
    }

    fn close(&self) {
        let _ = self
            .writer
            .lock()
            .unwrap()
            .shutdown(std::net::Shutdown::Both);
    }
}

/// The test extension's outbound link in the `pdo runner` process.
pub(super) fn transport(
    args: &RunnerModeArgs,
    inbound: Arc<dyn FrameSink>,
) -> Option<Box<dyn FrameLink>> {
    let addr = args.value("connect")?;
    // What it declares at its opening (ADR-0133), where the test reads it.
    if let (Some(home), Some(name)) = (std::env::var_os("HOME"), args.value("name")) {
        let declared = args
            .inherited_sessions_stopped()
            .map(|n| n.to_string())
            .unwrap_or_default();
        let _ = std::fs::write(
            PathBuf::from(home).join(format!(".pdo-test-inherited-{name}")),
            declared,
        );
    }
    let stream = TcpStream::connect(addr).ok()?;
    let older = Older {
        declares_nothing: false,
        says_revision: None,
    };
    let cut = Arc::new(AtomicBool::new(false));
    TcpLink::over(stream, inbound, cut, older, Arc::default())
        .ok()
        .map(|link| Box::new(link) as Box<dyn FrameLink>)
}

/// The child's side: `pdo runner` with the test extension. A no-op when run
/// without a Runner to be (`--ignored`).
#[test]
#[ignore = "the Runner process of the tests of the provided Runners"]
fn runner_child() {
    let Ok(args) = std::env::var(ARGS_ENV) else {
        return;
    };
    let args = ["pdo", "runner"]
        .into_iter()
        .map(String::from)
        .chain(args.split('\x1f').map(String::from));
    let code = pdo::main_from(args, || TestExtension::new(Refusal::Nothing).0.boxed());
    let code = (0..=u8::MAX)
        .find(|n| std::process::ExitCode::from(*n) == code)
        .expect("an exit code is a u8");
    std::process::exit(i32::from(code));
}
