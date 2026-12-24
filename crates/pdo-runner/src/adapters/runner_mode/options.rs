//! What `pdo runner` reads from its command line, with its defaults.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context};
use pdo_extension_api::{RunnerModeArgs, RunnerPrivateDirs};

use crate::adapters::private_dirs::OwnPrivateDirs;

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
    /// On its stop signal (ADR-0133), how long the Runner asks the daemon to
    /// give a node at work to end its turn before it is cut.
    pub drain_turn_delay: Duration,
    /// On its stop signal, how long past [`Self::drain_turn_delay`] it waits
    /// for the daemon to say it is drained before it stops anyway.
    pub drain_grace: Duration,
    /// How often the Runner probes the versions of its harnesses (each one
    /// also before every launch of a node), declaring them when they changed;
    /// zero: never (its `Welcome` declares none).
    pub harness_probe: Duration,
    /// Who makes the Dossiers privés of its Runs: an extension's
    /// (`Extension::runner_private_dirs`), never from the command line.
    /// `None`: the Runner, under `<root>/.private`.
    pub private_dirs: Option<Arc<dyn RunnerPrivateDirs>>,
}

impl RunnerModeOptions {
    /// The options `args` names (`--root`, `--name`, `--tmux-cmd`,
    /// `--heartbeat-ms`, `--resend-ms`, `--completion-wait-ms`,
    /// `--reconnect-ms`, `--disk-measure-ms`, `--transcript-ms`,
    /// `--drain-turn-ms`, `--drain-grace-ms`, `--harness-probe-ms`, and the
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
            drain_turn_delay: ms(
                "drain-turn-ms",
                pdo_extension_api::DRAIN_TURN_DELAY.as_millis() as u64,
            )?,
            drain_grace: ms("drain-grace-ms", 30_000)?,
            harness_probe: ms("harness-probe-ms", 600_000)?,
            private_dirs: None,
        })
    }

    /// Who makes the Dossiers privés: hidden from its workspaces when the
    /// Runner does, at an absolute path (a session's directory is not the
    /// Runner's).
    pub(super) fn private_dirs(&self) -> Arc<dyn RunnerPrivateDirs> {
        self.private_dirs.clone().unwrap_or_else(|| {
            let root = std::path::absolute(&self.root).unwrap_or_else(|_| self.root.clone());
            Arc::new(OwnPrivateDirs::under(root.join(".private")))
        })
    }
}
