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
//! The transcript of every live Tentative is relayed to the daemon while it
//! runs ([`transcripts`]). Each repository a Run clones goes through its
//! Dépôt de référence under the root, unless `--reference off`
//! ([`reference`]).

mod clone;
mod conversation;
mod deliver;
mod disk;
mod handle;
mod link;
mod live;
mod liveness;
mod reference;
mod relay;
mod sent;
mod terminal;
mod transcripts;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, Context};
use pdo_extension_api::{FrameLink, FrameSink, RunnerModeArgs};
use pdo_sandbox::application::ports::{BoxFuture, SandboxProfileRepository, StoreError};
use pdo_sandbox::domain::profile::draft::ProfileDraft;
use pdo_sandbox::domain::profile::ProfileDiff;
use pdo_session::adapters::tmux::TmuxCli;
use pdo_session::application::ports::Tmux;
use tokio::sync::mpsc::unbounded_channel;
use tracing::{info, warn};

use crate::adapters::embedded::{EmbeddedOptions, EmbeddedRunner};
use crate::application::Runner;
use crate::domain::contract::wire::{from_frame, to_frame};
use crate::domain::contract::{AgentReply, AttemptKey, FromRunner, ToRunner};
pub(crate) use link::CurrentLink;
use link::{reconnect, Inbound, LinkSink};

/// What `pdo runner` reads from its command line.
#[derive(Debug, Clone)]
pub struct RunnerModeOptions {
    /// Where the Runs are cloned: `<root>/<run id>/`.
    pub root: PathBuf,
    /// How the Runner names itself on the link.
    pub name: String,
    /// Replaces the harness tail of a node session (a test seam, as the
    /// daemon's).
    pub tmux_cmd_override: Option<String>,
    /// How often the Runner says it is alive, with its sessions' probes.
    pub heartbeat: Duration,
    /// How often the reliable events not yet acknowledged are sent again.
    pub resend: Duration,
    /// How long an agent's `pdo complete` waits for the daemon before it is
    /// answered « accepted, applied when the link is back ».
    pub completion_wait: Duration,
    /// How long the Runner tries to link again once its link closed, its
    /// sessions running on, before it stops and ends them.
    pub reconnect: Duration,
    /// How often the Runner measures the *Empreinte disque* of its Runs (its
    /// filesystem is read at every beat).
    pub disk_measure: Duration,
    /// How often the transcripts of the live Tentatives are relayed: at most
    /// one delta per Tentative per period.
    pub transcript: Duration,
    /// Its Dépôts de référence (`--reference`, `--reference-max-size`,
    /// `--reference-max-age`).
    pub reference: pdo_extension_api::ReferenceRepos,
}

impl RunnerModeOptions {
    /// The options `args` names (`--root`, `--name`, `--tmux-cmd`,
    /// `--heartbeat-ms`, `--resend-ms`, `--completion-wait-ms`,
    /// `--reconnect-ms`, `--disk-measure-ms`, `--transcript-ms`, and the
    /// Dépôts de référence's `--reference…`), with their defaults.
    pub fn from_args(args: &RunnerModeArgs) -> anyhow::Result<Self> {
        let ms = |name: &str, default: u64| -> anyhow::Result<Duration> {
            Ok(Duration::from_millis(match args.value(name) {
                Some(v) => v
                    .parse()
                    .with_context(|| format!("--{name} must be milliseconds, not `{v}`"))?,
                None => default,
            }))
        };
        let root = match args.value("root") {
            Some(root) => PathBuf::from(root),
            None => std::env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or_else(|| anyhow!("no --root and no HOME to put the Runs under"))?
                .join(".pdo")
                .join("runner"),
        };
        Ok(Self {
            root,
            name: args
                .value("name")
                .map(String::from)
                .unwrap_or_else(|| format!("runner-{}", std::process::id())),
            tmux_cmd_override: args.value("tmux-cmd").map(String::from),
            heartbeat: ms("heartbeat-ms", 5_000)?,
            resend: ms("resend-ms", 15_000)?,
            completion_wait: ms("completion-wait-ms", 120_000)?,
            reconnect: ms("reconnect-ms", 600_000)?,
            disk_measure: ms("disk-measure-ms", 300_000)?,
            transcript: ms("transcript-ms", 2_000)?,
            reference: args.reference_repos().map_err(|e| anyhow!(e))?,
        })
    }
}

/// A Runner hosts no sandbox: no staging profile.
struct NoProfiles;

impl SandboxProfileRepository for NoProfiles {
    fn get<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Option<ProfileDiff>, StoreError>> {
        Box::pin(async { Ok(None) })
    }
    fn list(&self) -> BoxFuture<'_, Result<Vec<ProfileDiff>, StoreError>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn upsert<'a>(
        &'a self,
        _: &'a str,
        _: &'a ProfileDraft,
    ) -> BoxFuture<'a, Result<ProfileDiff, StoreError>> {
        Box::pin(async { Err(StoreError("a Runner hosts no sandbox profile".into())) })
    }
    fn delete<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<bool, StoreError>> {
        Box::pin(async { Ok(false) })
    }
}

/// One Run the Runner holds.
#[derive(Debug, Clone)]
pub(crate) struct ClonedRun {
    /// Where it is cloned: the Runner's counterpart of the daemon's
    /// repository.
    pub workspace_root: PathBuf,
    /// Where its branch is pushed.
    pub url: String,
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
    /// The newest Tentative launched per `(run, node)`: what a `pdo
    /// complete` from that node completes.
    pub launched: Mutex<HashMap<(String, String), AttemptKey>>,
    /// Every session launched here, probed with the heartbeat.
    pub sessions: Mutex<HashSet<String>>,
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
    /// `$HOME` of the sessions: where `claude` writes its transcripts.
    pub home: PathBuf,
    /// What was relayed of each live Tentative's `live/` folder.
    pub live_reported: Mutex<HashMap<AttemptKey, crate::domain::live_relay::Reported>>,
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
}

impl RunnerSide {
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

    /// End the sessions launched here (`run_id`'s only, or all).
    pub(crate) fn end_sessions(&self, run_id: Option<&str>) {
        let ended: Vec<String> = {
            let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            let ended: Vec<String> = sessions
                .iter()
                .filter(|s| {
                    run_id.is_none()
                        || crate::application::registry::run_of_session(s).as_deref() == run_id
                })
                .cloned()
                .collect();
            for s in &ended {
                sessions.remove(s);
            }
            ended
        };
        for session in &ended {
            self.untrack(session);
        }
        for session in ended {
            self.tmux.kill(&session);
        }
    }
}

/// How long a dead pane waits for the beat that reads it: tmux's default, or
/// twelve beats when they are slower.
fn dead_pane_grace(heartbeat: Duration) -> Duration {
    pdo_session::adapters::tmux::DEAD_PANE_GRACE.max(heartbeat * 12)
}

/// Run `pdo runner` until its link to the daemon closes and cannot be opened
/// again within [`RunnerModeOptions::reconnect`]: its sessions, its clones
/// and its outbox outlive a cut. `transport` opens the outbound link (the
/// extensions' `runner_transport`), handing frames from the daemon to the
/// sink it is given; `None` when no extension carries one. On stopping, the
/// Runner ends every session it launched.
pub async fn serve(
    options: RunnerModeOptions,
    mut transport: impl FnMut(Arc<dyn FrameSink>) -> Option<Box<dyn FrameLink>>,
) -> anyhow::Result<()> {
    std::fs::create_dir_all(&options.root)
        .with_context(|| format!("create the Runner's root {}", options.root.display()))?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .context("bind the agent API relay")?;
    let port = listener.local_addr()?.port();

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
        TmuxCli::for_daemon(port).keeping_dead_panes_for(dead_pane_grace(options.heartbeat)),
    );
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let embedded = EmbeddedRunner::new(
        tmux.clone(),
        Arc::new(NoProfiles),
        Arc::new(LinkSink(link.clone())),
        EmbeddedOptions {
            daemon_port: port,
            tmux_cmd_override: options.tmux_cmd_override.clone(),
            docker_cmd_override: None,
            sandbox_home_override: None,
        },
    );
    let side = Arc::new(RunnerSide {
        options: options.clone(),
        embedded,
        tmux,
        link: current.clone(),
        runs: Mutex::default(),
        launched: Mutex::default(),
        sessions: Mutex::default(),
        tentatives: Mutex::default(),
        exits_pending: Mutex::default(),
        calls: Mutex::default(),
        next_call: std::sync::atomic::AtomicU64::new(1),
        terminals: terminal::Terminals::default(),
        home,
        live_reported: Mutex::default(),
        live_gate: Mutex::default(),
        disk: Mutex::default(),
        transcripts: transcripts::TranscriptRelay::default(),
        references: reference::ReferenceStore::new(&options.root, options.reference),
    });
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
            resend.tick().await;
            loop {
                tokio::select! {
                    _ = beat.tick() => {
                        let side = side.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            side.beat();
                            side.relay_live();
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
                }
            }
        })
    };

    loop {
        while let Some(Some(frame)) = rx.recv().await {
            let message: ToRunner = match from_frame(frame) {
                Ok(m) => m,
                Err(e) => {
                    warn!("{e}");
                    continue;
                }
            };
            handle::dispatch(&side, message);
        }
        current.set(None);
        // The next link says again whether its daemon takes the relay.
        side.transcripts.enable(false);
        side.terminals.close_all();
        if !reconnect(&mut transport, &tx, &current, &side).await {
            break;
        }
    }
    relay.abort();
    timers.abort();
    let ending = side.clone();
    let _ = tokio::task::spawn_blocking(move || ending.end_sessions(None)).await;
    info!(
        "pdo runner `{}`: the link is gone, its sessions ended, stopping",
        options.name
    );
    Ok(())
}

#[cfg(test)]
mod tests;
