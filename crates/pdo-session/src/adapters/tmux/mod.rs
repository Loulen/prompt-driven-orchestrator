//! The tmux adapter: the one implementation of the [`Tmux`] port, pinned to
//! the daemon's private socket. Nothing else in PDO shells out to `tmux`.

mod clients;
mod launch_file;
mod lifecycle;
mod text;

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use pdo_harness::adapters::binary_path::harness_probe_path;

use crate::application::ports::{PaneExit, Tmux};
use crate::domain::names::tmux_socket_name;

/// Build a `Command` for `tmux -L <socket>`. Use this everywhere we shell
/// out — never `Command::new("tmux")` directly.
fn tmux(socket: &str) -> std::process::Command {
    let mut c = std::process::Command::new("tmux");
    c.args(["-L", socket]);
    c
}

/// The `tmux` binary on the daemon's private socket (`tmux -L pdo-<port>`).
#[derive(Debug, Clone)]
pub struct TmuxCli {
    socket: String,
    /// How long a session's pane outlives its process (`remain-on-exit`), so
    /// that its exit status and its last lines can still be read; `None` when
    /// it closes with its process.
    dead_pane_grace: Option<Duration>,
}

/// How long a dead pane waits for its reader before tmux closes it itself
/// ([`TmuxCli::keeping_dead_panes`]): many beats of a Runner, so a reader
/// alive reads it first; bounded, so a reader gone leaks no server.
pub const DEAD_PANE_GRACE: Duration = Duration::from_secs(60);

impl TmuxCli {
    /// The socket of the daemon listening on `daemon_port`.
    pub fn for_daemon(daemon_port: u16) -> Self {
        Self::on_socket(tmux_socket_name(daemon_port))
    }

    /// An explicit socket name.
    pub fn on_socket(socket: impl Into<String>) -> Self {
        Self {
            socket: socket.into(),
            dead_pane_grace: None,
        }
    }

    /// The same socket, whose sessions keep their pane once their process
    /// exited ([`Tmux::pane_exit`]): whoever reads the pane closes the
    /// session. The daemon's socket never does (ADR-0032: the exit of the
    /// agent is the death of its session). A pane nobody read is closed by
    /// tmux after [`DEAD_PANE_GRACE`]: a reader that died (a Runner killed)
    /// leaves no server behind.
    pub fn keeping_dead_panes(self) -> Self {
        self.keeping_dead_panes_for(DEAD_PANE_GRACE)
    }

    /// [`Self::keeping_dead_panes`], with a dead pane closed after `grace`
    /// (whole seconds, at least one).
    pub fn keeping_dead_panes_for(mut self, grace: Duration) -> Self {
        self.dead_pane_grace = Some(grace);
        self
    }
}

impl Tmux for TmuxCli {
    fn socket(&self) -> &str {
        &self.socket
    }

    fn session_path(&self) -> String {
        // Cached `OnceLock`: a cheap clone after the first probe.
        harness_probe_path()
    }

    fn new_session(
        &self,
        name: &str,
        working_dir: &Path,
        script: &str,
        what: Option<&str>,
    ) -> anyhow::Result<()> {
        self.new_session_with_env(name, working_dir, script, what, &[])
    }

    fn new_session_with_env(
        &self,
        name: &str,
        working_dir: &Path,
        script: &str,
        what: Option<&str>,
        env: &[(&str, &str)],
    ) -> anyhow::Result<()> {
        lifecycle::new_session(
            &self.socket,
            name,
            working_dir,
            script,
            what,
            env,
            self.dead_pane_grace,
        )
    }

    fn session_env(&self, name: &str, var: &str) -> Option<String> {
        lifecycle::session_env(&self.socket, name, var)
    }

    fn kill(&self, name: &str) {
        lifecycle::kill(&self.socket, name);
        if self.dead_pane_grace.is_some() {
            lifecycle::forget_exit(&self.socket, name);
        }
    }

    fn session_exists(&self, name: &str) -> bool {
        lifecycle::session_exists(&self.socket, name)
    }

    fn session_closed_at(&self, name: &str) -> Option<std::time::SystemTime> {
        lifecycle::session_closed_at(&self.socket, name)
    }

    fn last_output_at(&self, name: &str) -> Option<std::time::SystemTime> {
        lifecycle::last_output_at(&self.socket, name)
    }

    fn pane_exit(&self, name: &str) -> Option<PaneExit> {
        lifecycle::pane_exit(&self.socket, name)
    }

    fn server_alive(&self) -> Option<bool> {
        lifecycle::server_alive(&self.socket)
    }

    fn list_pdo_sessions(&self) -> HashSet<String> {
        lifecycle::list_pdo_sessions(&self.socket)
    }

    fn pane_pids(&self, name: &str) -> Vec<u32> {
        lifecycle::pane_pids(&self.socket, name)
    }

    fn server_pid(&self) -> Option<u32> {
        lifecycle::server_pid(&self.socket)
    }

    fn is_attached(&self, name: &str) -> bool {
        lifecycle::is_attached(&self.socket, name)
    }

    fn capture(&self, name: &str) -> Option<String> {
        lifecycle::capture(&self.socket, name)
    }

    fn send_keys(&self, name: &str, text: &str) {
        text::send_keys(&self.socket, name, text)
    }

    fn paste(&self, name: &str, text: &str) {
        text::paste_text(&self.socket, name, text)
    }

    fn paste_without_enter(&self, name: &str, text: &str) -> bool {
        text::paste_without_enter(&self.socket, name, text)
    }

    fn press_enter(&self, name: &str) -> bool {
        text::press_enter(&self.socket, name)
    }

    fn send_keystroke(&self, name: &str, key: &pdo_harness::probes::Keystroke) -> bool {
        text::send_keystroke(&self.socket, name, key)
    }

    fn attach_argv(&self, name: &str, ignore_size: bool) -> Vec<String> {
        clients::attach_argv(&self.socket, name, ignore_size)
    }

    fn attach_command(&self, name: &str) -> String {
        clients::attach_command(&self.socket, name)
    }

    fn set_client_ignore_size(&self, client_pid: u32, ignore_size: bool) -> bool {
        clients::set_ignore_size(&self.socket, client_pid, ignore_size)
    }
}
