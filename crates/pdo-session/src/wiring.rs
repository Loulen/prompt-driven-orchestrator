//! What the composition root plugs into the context: its ports and its knobs.

use std::path::PathBuf;
use std::sync::Arc;

use pdo_kernel::event_bus::EventBus;
use pdo_kernel::extension_host::ExtensionHost;

use crate::application::hosted::HostedPorts;
use crate::application::ports::{
    AssistantHarness, DaemonGauges, NodeInputs, NodePanes, NodeQuestions, NodeWaits, RunProjects,
    RunShells, SessionOwners, Templates, TerminalWindow, Tmux,
};
use crate::application::support::{CoreRepository, SupportAgents, SupportSkills};

/// Every port the context needs, as the composition root plugs them in.
pub struct SessionPorts {
    pub tmux: Arc<dyn Tmux>,
    /// The Run facts behind a declared wait (implemented by the `run` side).
    pub waits: Arc<dyn NodeWaits>,
    /// The Run facts behind a node's pane (implemented by the `run` side).
    pub panes: Arc<dyn NodePanes>,
    /// The native questions of a node's transcript (implemented by the `run`
    /// side, CORE-366).
    pub questions: Arc<dyn NodeQuestions>,
    /// The Profil de saisie of a node's harness (implemented by the `run`
    /// side, CORE-488).
    pub inputs: Arc<dyn NodeInputs>,
    /// The Runs a shell opens in (implemented by the `run` side).
    pub shells: Arc<dyn RunShells>,
    /// The owners of the live sessions (implemented by the `run` side).
    pub owners: Arc<dyn SessionOwners>,
    /// The status bar's daemon-wide gauges.
    pub gauges: Arc<dyn DaemonGauges>,
    /// The templates the assistant works on (implemented by the `pipeline` side).
    pub templates: Arc<dyn Templates>,
    pub assistant_harness: Arc<dyn AssistantHarness>,
    pub terminal_window: Arc<dyn TerminalWindow>,
    pub extensions: Arc<dyn ExtensionHost>,
    /// The Projets of a Run, its sessions' Operations are in (CORE-3).
    pub projects: Arc<dyn RunProjects>,
    /// Where the Sessions hébergées are recorded, resolve their folder and
    /// harness, and take their slot of the Cap (ADR-0092).
    pub hosted: HostedPorts,
    /// Which agent a choice resolves to, for the Agents de support.
    pub support: Arc<dyn SupportAgents>,
    /// The kernel's bus, where the Agents de support tell what changed of
    /// them (hence `/ws`).
    pub events: Arc<dyn EventBus>,
    /// The skills the Agents de support receive.
    pub support_skills: Arc<dyn SupportSkills>,
    /// The public repository of the core, the Agents de support read it at
    /// the instance's tag.
    pub core_repository: Arc<dyn CoreRepository>,
}

/// The daemon's knobs the context reads.
#[derive(Debug, Clone)]
pub struct SessionOptions {
    pub daemon_port: u16,
    pub repo_root: PathBuf,
    /// Replaces the harness tail of a session (the per-daemon test seam).
    pub tmux_cmd_override: Option<String>,
    /// Extra WebSocket origins (`PDO_ALLOWED_WS_ORIGINS`), parsed at boot.
    pub allowed_ws_origins: Vec<String>,
    /// The state folder of the Agents de support: one folder per Actor.
    pub support_root: PathBuf,
    /// Where the clones of the core the Agents de support read are kept, one
    /// per tag.
    pub core_source_root: PathBuf,
}
