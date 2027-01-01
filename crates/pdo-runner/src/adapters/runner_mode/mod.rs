//! The `pdo runner` mode (CORE-388): the execution of Runs in a process of
//! its own, on a machine of its own, reached by the daemon through the link
//! an extension carries.
//!
//! It is the embedded Runner's mechanics (tmux on its own socket, git
//! worktrees and merges) over a **cloned workspace**: each Run it takes is
//! cloned under its root from the branch the daemon pushed, and its branch is
//! pushed again after every node. The agents' calls to the daemon's API go to
//! a relay on the Runner's loopback ([`relay`]), which the sessions it
//! launches know as `PDO_DAEMON_URL`; a `pdo complete` is also kept in its
//! outbox and sent again until the daemon applied it. A terminal opened in
//! the browser is attached here and piped through the link ([`terminal`]).
//! The transcript of every live Tentative is relayed to the daemon while it runs
//! ([`transcripts`]). Each repository a Run clones goes through its Dépôt de
//! référence under the root, unless `--reference off` ([`reference`]).

mod clone;
mod clone_state;
mod conversation;
mod deliver;
mod disk;
mod drain;
mod end_of_run;
mod gestures;
mod handle;
mod harnesses;
mod inherited;
mod link;
mod live;
mod liveness;
mod no_profiles;
mod no_repository;
mod options;
mod ports;
mod prepare;
mod probed;
mod reference;
mod relay;
mod resume_point;
mod seed;
mod sent;
mod tentative;
mod terminal;
mod transcripts;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, Context};
use pdo_extension_api::{FrameLink, FrameSink};
use pdo_session::adapters::tmux::TmuxCli;
use pdo_session::application::ports::Tmux;
use tokio::sync::mpsc::unbounded_channel;
use tracing::{info, warn};

use crate::adapters::embedded::{EmbeddedOptions, EmbeddedRunner};
use crate::application::Runner;
use crate::domain::contract::wire::{from_frame, to_frame};
use crate::domain::contract::{AgentReply, AttemptKey, FromRunner, ToRunner};
use drain::{Drain, Next};
pub(crate) use link::CurrentLink;
use link::{reconnect, Inbound, LinkSink};
pub use options::RunnerModeOptions;
pub(crate) use reference::redact;

/// One Run the Runner holds.
#[derive(Debug, Clone)]
pub(crate) struct ClonedRun {
    /// Where it is cloned: the Runner's counterpart of the daemon's
    /// repository; the Run's own run dir without a repository.
    pub workspace_root: PathBuf,
    /// Where its branch is pushed; `None` without a repository.
    pub url: Option<String>,
    pub git_env: Vec<(String, String)>,
}

/// The Runner's state, shared by the main loop, the relay and the timers.
pub(crate) struct RunnerSide {
    pub options: RunnerModeOptions,
    pub embedded: Arc<EmbeddedRunner>,
    pub tmux: Arc<dyn Tmux>,
    /// The link to the daemon and the version it settled on.
    pub link: Arc<CurrentLink>,
    pub runs: Mutex<HashMap<String, ClonedRun>>,
    /// The Tentatives launched here: what a `pdo complete` of a node's iteration completes.
    pub launched: Mutex<crate::domain::guarantees::CompletionTargets>,
    /// Every session launched here, probed with the heartbeat.
    pub sessions: Mutex<probed::ProbedSessions>,
    /// The sessions that run a Tentative, whose death the Runner tells
    /// (`SessionEnded`): untracked once the daemon ends them or their agent
    /// asked to complete.
    pub tentatives: Mutex<HashMap<String, AttemptKey>>,
    /// The dead panes whose exit status tmux does not know yet, since when.
    pub exits_pending: Mutex<HashMap<String, std::time::Instant>>,
    /// The agents' calls waiting for the daemon's answer.
    pub calls: Mutex<HashMap<u64, tokio::sync::oneshot::Sender<AgentReply>>>,
    pub next_call: std::sync::atomic::AtomicU64,
    pub terminals: terminal::Terminals,
    /// The port streams of the daemon's mounts de port (revision 7).
    pub(crate) ports: ports::Ports,
    /// `$HOME` of the sessions: where `claude` writes its transcripts.
    pub home: PathBuf,
    /// What was relayed of each live Tentative's `live/` and `out/` folders.
    pub folders_reported: Mutex<
        HashMap<
            (AttemptKey, crate::domain::folder_relay::RelayedFolder),
            crate::domain::folder_relay::Reported,
        >,
    >,
    /// The gestures on each session, one at a time.
    pub gestures: gestures::SessionGestures,
    /// The Runs the daemon forgot: a launch of theirs that ends after it
    /// creates nothing that lives on.
    pub forgotten: Mutex<HashSet<String>>,
    /// Held while a live report is read and sent, and while a completion
    /// collects and sends the iteration: a report never leaves after the
    /// completion of its Tentative, with older files.
    pub live_gate: Mutex<()>,
    /// The last measurement of the footprints of its Runs.
    pub disk: Mutex<disk::Measured>,
    /// The transcripts relayed while their Tentative runs.
    pub transcripts: transcripts::TranscriptRelay,
    /// The Dépôts de référence the Runs are cloned through.
    pub references: reference::ReferenceStore,
    /// Its Drain on its stop signal (ADR-0133).
    pub drain: Drain,
    /// How many sessions a previous process left on its root, stopped at its
    /// start: what its Welcome declares.
    pub inherited_sessions_stopped: Option<u32>,
    /// Its Instance (ADR-0133): what its Welcome says on every link, new at
    /// each start of the process.
    pub instance: String,
    /// The lists of the Runs the daemon entrusts to it (ADR-0136).
    pub entrusting: end_of_run::Entrusting,
    /// The versions of its harnesses, as it declares them (revision 10).
    pub harnesses: harnesses::HarnessProbe,
}

impl RunnerSide {
    /// A Runner that holds nothing yet. `inherited`: the sessions a previous
    /// process left on its root, stopped.
    fn new(
        options: RunnerModeOptions,
        embedded: Arc<EmbeddedRunner>,
        tmux: Arc<dyn Tmux>,
        link: Arc<CurrentLink>,
        home: PathBuf,
        inherited: Option<u32>,
    ) -> Self {
        Self {
            references: reference::ReferenceStore::new(&options.root, options.reference),
            options,
            embedded,
            tmux,
            link,
            home,
            inherited_sessions_stopped: inherited,
            instance: drain::new_instance(),
            next_call: std::sync::atomic::AtomicU64::new(1),
            runs: Mutex::default(),
            launched: Mutex::default(),
            sessions: Mutex::default(),
            tentatives: Mutex::default(),
            exits_pending: Mutex::default(),
            calls: Mutex::default(),
            terminals: terminal::Terminals::default(),
            ports: ports::Ports::default(),
            folders_reported: Mutex::default(),
            gestures: gestures::SessionGestures::default(),
            forgotten: Mutex::default(),
            live_gate: Mutex::default(),
            disk: Mutex::default(),
            transcripts: transcripts::TranscriptRelay::default(),
            drain: Drain::default(),
            entrusting: end_of_run::Entrusting::default(),
            harnesses: harnesses::HarnessProbe::default(),
        }
    }

    pub(crate) fn send(&self, message: &FromRunner) -> bool {
        self.link.send(to_frame(message)).is_ok()
    }

    pub(crate) fn run(&self, run_id: &str) -> anyhow::Result<ClonedRun> {
        self.runs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(run_id)
            .cloned()
            .ok_or_else(|| anyhow!("run {run_id} is not cloned on this Runner"))
    }

    /// Write this Runner's relay where a command marks the daemon's URL.
    pub(crate) fn own_daemon_url(&self, text: &mut String, env: &mut [(String, String)]) {
        let own = format!("http://127.0.0.1:{}", self.embedded.options().daemon_port);
        let marker = crate::domain::contract::wire::DAEMON_URL;
        *text = text.replace(marker, &own);
        for (_, value) in env.iter_mut() {
            *value = value.replace(marker, &own);
        }
    }
}

/// Run `pdo runner` until its link to the daemon closes and cannot be opened
/// again within [`RunnerModeOptions::reconnect`] (its sessions, its clones
/// and its outbox outlive a cut), or until it is drained after its stop
/// signal (`SIGTERM`, ADR-0133). `transport` opens the outbound link (the
/// extensions' `runner_transport`), handing frames from the daemon to the
/// sink it is given, and told how many sessions a previous process left on
/// the root, stopped before the first link opens (`None`: one could not be,
/// no proof); `None` when no extension carries one. On stopping, the Runner
/// ends every session on its socket and every process left in its
/// workspaces (ADR-0136).
pub async fn serve(
    options: RunnerModeOptions,
    transport: impl FnMut(Arc<dyn FrameSink>, Option<u32>) -> Option<Box<dyn FrameLink>>,
) -> anyhow::Result<()> {
    serve_until(options, transport, drain::stop_signal()).await
}

/// [`serve`], drained when `stop` resolves rather than on `SIGTERM`.
pub async fn serve_until(
    options: RunnerModeOptions,
    mut transport: impl FnMut(Arc<dyn FrameSink>, Option<u32>) -> Option<Box<dyn FrameLink>>,
    stop: impl std::future::Future<Output = ()>,
) -> anyhow::Result<()> {
    std::fs::create_dir_all(&options.root)
        .with_context(|| format!("create the Runner's root {}", options.root.display()))?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .context("bind the agent API relay")?;
    let port = listener.local_addr()?.port();

    // What a previous process left on the root stops before the link opens:
    // the provider reads that count as the proof of its loss.
    let inherited = drain::stop_inherited(&options).await;
    let mut transport = move |sink: Arc<dyn FrameSink>| transport(sink, inherited);

    let (tx, mut rx) = unbounded_channel();
    let first = transport(Arc::new(Inbound(tx.clone()))).ok_or_else(|| {
        anyhow!(
            "no extension of this binary carries a link to the daemon: `pdo runner` needs one \
             that implements `runner_transport`"
        )
    })?;
    let current = Arc::new(CurrentLink::default());
    current.set(Some(Arc::from(first)));
    let link: Arc<dyn FrameLink> = current.clone();

    // A session's pane outlives its process, so that its exit status and its
    // last lines can be told (`beat`), for many beats however slow they are.
    let tmux: Arc<dyn Tmux> = Arc::new(
        TmuxCli::for_daemon(port)
            .keeping_dead_panes_for(liveness::dead_pane_grace(options.heartbeat)),
    );
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let embedded = EmbeddedRunner::new(
        tmux.clone(),
        Arc::new(no_profiles::NoProfiles),
        Arc::new(LinkSink(link.clone())),
        EmbeddedOptions {
            daemon_port: port,
            tmux_cmd_override: options.tmux_cmd_override.clone(),
            docker_cmd_override: None,
            sandbox_home_override: None,
            pdo_bin_override: None,
            private_dirs: Some(options.private_dirs()),
        },
    );
    let side = Arc::new(RunnerSide::new(
        options.clone(),
        embedded,
        tmux,
        current.clone(),
        home,
        inherited,
    ));
    info!(
        "pdo runner `{}` up: Runs under {}, agent API relayed on 127.0.0.1:{port}, {}",
        options.name,
        options.root.display(),
        reference::describe(options.reference)
    );

    let relay = tokio::spawn(relay::serve(side.clone(), listener));
    let timers = {
        let side = side.clone();
        tokio::spawn(async move {
            let mut beat = tokio::time::interval(side.options.heartbeat);
            let mut resend = tokio::time::interval(side.options.resend);
            let mut measure = tokio::time::interval(side.options.disk_measure);
            let mut transcript = tokio::time::interval(side.options.transcript);
            transcript.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            let mut sweep = tokio::time::interval(side.references.sweep_period());
            sweep.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            // Its first tick probes the harnesses at the start; zero: never.
            let probe = side.options.harness_probe;
            let mut harness = tokio::time::interval(probe.max(Duration::from_secs(1)));
            harness.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            resend.tick().await;
            loop {
                tokio::select! {
                    _ = beat.tick() => {
                        let side = side.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            side.beat();
                            side.relay_folders();
                        })
                        .await;
                    }
                    _ = resend.tick() => side.embedded.resend_unacknowledged(),
                    _ = measure.tick() => {
                        let side = side.clone();
                        let _ = tokio::task::spawn_blocking(move || side.measure_disk()).await;
                    }
                    _ = transcript.tick() => {
                        let side = side.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            side.transcripts.beat(&side.home, &|m| side.send(m))
                        })
                        .await;
                    }
                    // Not awaited: a long sweep never delays the beat.
                    _ = sweep.tick() => {
                        let side = side.clone();
                        drop(tokio::task::spawn_blocking(move || {
                            side.references.sweep(std::time::SystemTime::now())
                        }));
                    }
                    _ = harness.tick() => side.probe_harnesses_soon(),
                }
            }
        })
    };

    tokio::pin!(stop);
    let mut stopping = false;
    let mut deadline: Option<tokio::time::Instant> = None;
    loop {
        let next = tokio::select! {
            frame = rx.recv() => Next::Frame(frame),
            _ = &mut stop, if !stopping => Next::Stop,
            _ = side.drain.notified(), if deadline.is_some() => Next::Drained,
            _ = drain::sleep_until(deadline), if deadline.is_some() => Next::Deadline,
        };
        match next {
            Next::Frame(Some(Some(frame))) => match from_frame::<ToRunner>(frame) {
                Ok(message) => handle::dispatch(&side, message),
                Err(e) => warn!("{e}"),
            },
            Next::Frame(_) => {
                current.set(None);
                // The next link says again whether its daemon takes the relay.
                side.transcripts.enable(false);
                side.terminals.close_all();
                side.ports.close_all();
                // Draining, nobody is left to set its Runs aside; a stop
                // signal while it links again stops it at once.
                if side.drain.draining() {
                    break;
                }
                let linked = tokio::select! {
                    linked = reconnect(&mut transport, &tx, &current, &side) => linked,
                    _ = &mut stop, if !stopping => false,
                };
                if !linked {
                    break;
                }
            }
            Next::Stop => {
                stopping = true;
                match side.start_drain() {
                    Some(bound) => deadline = Some(tokio::time::Instant::now() + bound),
                    None => break,
                }
            }
            Next::Drained => {
                info!("pdo runner `{}`: drained, stopping", options.name);
                break;
            }
            Next::Deadline => {
                warn!(
                    "pdo runner `{}`: not drained in time, stopping",
                    options.name
                );
                break;
            }
        }
    }
    relay.abort();
    timers.abort();
    let ending = side.clone();
    let _ = tokio::task::spawn_blocking(move || ending.stop_everything()).await;
    info!("pdo runner `{}`: its sessions ended, stopped", options.name);
    Ok(())
}

#[cfg(test)]
mod tests;
