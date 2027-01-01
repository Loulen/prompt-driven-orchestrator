//! Launching the agent of a Run de session: what it reads first and the hooks
//! of its harness go in its Run's tree, never where it works.

use std::path::Path;

use anyhow::{bail, Result};
use pdo_harness::probes::TurnEndArming;
use tracing::info;

use super::session_env::new_attempt_session;
use super::{prompt_dir, write_session_settings};
use crate::application::ports::Tmux;
use crate::domain::launch::{HostedScript, SandboxWrap, SessionTail};
use crate::domain::names::{prompt_file_name, HOSTED_NODE};

/// The agent of a Run de session, everything resolved but its harness.
pub struct HostedAgent<'a> {
    pub session: &'a str,
    pub daemon_port: u16,
    /// Where it works: nothing is written there.
    pub working_dir: &'a Path,
    /// The tree of its Run, whose `.pdo/prompts` takes its files.
    pub files_in: &'a Path,
    /// Its `PDO_LIVE_DIR`, created.
    pub live_dir: &'a Path,
    /// What it reads first; nothing when blank.
    pub prompt: &'a str,
    /// Back into the conversation of its tail: `prompt` is not read again.
    pub resume: bool,
    /// What it reads first back in its conversation (why it moved, the
    /// answer kept for it); nothing for a plain relaunch.
    pub message: Option<&'a str>,
    pub turn_end: TurnEndArming,
    /// Replaces the agent (the per-daemon test seam).
    pub cmd_override: Option<&'a str>,
    pub extension_env: &'a [(String, String)],
    pub attempt: Option<u32>,
}

/// Create the session of `agent`, on the harness of `tail`.
pub fn spawn_hosted(
    tmux: &dyn Tmux,
    agent: &HostedAgent<'_>,
    tail: SessionTail<'_>,
    sandbox: Option<&SandboxWrap<'_>>,
) -> Result<()> {
    let SessionTail::Agent {
        harness,
        model,
        effort,
        session_id,
    } = tail
    else {
        bail!("a session has an agent work");
    };
    std::fs::create_dir_all(agent.live_dir)?;
    let prompts = prompt_dir(agent.files_in)?;
    let (read_first, name) = if agent.resume {
        let name = format!("{HOSTED_NODE}-iter-1.resume.md");
        (agent.message.unwrap_or_default(), name)
    } else {
        (agent.prompt, prompt_file_name(HOSTED_NODE, 1))
    };
    let primer = if read_first.trim().is_empty() {
        None
    } else {
        let path = prompts.join(name);
        std::fs::write(&path, read_first)?;
        Some(path)
    };
    let settings = if harness.has_settings_hole() {
        write_session_settings(&prompts, HOSTED_NODE, 1, &harness.name, agent.turn_end)?
    } else {
        None
    };
    let session_path = tmux.session_path();
    let script = HostedScript {
        session: agent.session,
        daemon_port: agent.daemon_port,
        session_path: &session_path,
        live_dir: agent.live_dir,
        harness,
        primer: primer.as_deref(),
        model,
        effort,
        conversation: session_id,
        resume: agent.resume,
        settings: settings.as_deref(),
        sandbox,
        attempt: agent.attempt,
        cmd_override: agent.cmd_override,
        extension_env: agent.extension_env,
    }
    .build();
    new_attempt_session(
        tmux,
        agent.session,
        agent.working_dir,
        &script,
        Some("hosted"),
        agent.attempt,
    )?;
    info!("Spawned hosted session: {}", agent.session);
    Ok(())
}
