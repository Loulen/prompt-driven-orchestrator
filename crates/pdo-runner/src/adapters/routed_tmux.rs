//! The session context's tmux once Runs may run elsewhere (CORE-388): a
//! session of a Run on a provided Runner is driven on that Runner, any other
//! on the daemon's own socket. The use cases of the session context (a
//! message to a Node, the text of its terminal, the lift of a declared wait)
//! never know which.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, OnceLock, Weak};
use std::time::SystemTime;

use pdo_session::application::ports::Tmux;

use crate::application::registry::RunnerRegistry;

/// tmux, routed by session.
pub struct RoutedTmux {
    local: Arc<dyn Tmux>,
    registry: OnceLock<Weak<RunnerRegistry>>,
}

impl RoutedTmux {
    pub fn new(local: Arc<dyn Tmux>) -> Arc<Self> {
        Arc::new(Self {
            local,
            registry: OnceLock::new(),
        })
    }

    /// The daemon's own tmux.
    pub fn local(&self) -> &Arc<dyn Tmux> {
        &self.local
    }

    /// Route through `registry` from now on. Once.
    pub fn route(&self, registry: &Arc<RunnerRegistry>) {
        let _ = self.registry.set(Arc::downgrade(registry));
    }

    fn of(&self, session: &str) -> Arc<dyn Tmux> {
        self.registry
            .get()
            .and_then(Weak::upgrade)
            .and_then(|r| r.tmux_of_session(session))
            .unwrap_or_else(|| self.local.clone())
    }
}

impl Tmux for RoutedTmux {
    fn socket(&self) -> &str {
        self.local.socket()
    }

    fn session_path(&self) -> String {
        self.local.session_path()
    }

    fn new_session(
        &self,
        name: &str,
        working_dir: &Path,
        script: &str,
        what: Option<&str>,
    ) -> anyhow::Result<()> {
        self.of(name).new_session(name, working_dir, script, what)
    }

    fn new_session_with_env(
        &self,
        name: &str,
        working_dir: &Path,
        script: &str,
        what: Option<&str>,
        env: &[(&str, &str)],
    ) -> anyhow::Result<()> {
        self.of(name)
            .new_session_with_env(name, working_dir, script, what, env)
    }

    fn session_env(&self, name: &str, var: &str) -> Option<String> {
        self.of(name).session_env(name, var)
    }

    fn kill(&self, name: &str) {
        self.of(name).kill(name);
    }

    fn session_exists(&self, name: &str) -> bool {
        self.of(name).session_exists(name)
    }

    fn session_closed_at(&self, name: &str) -> Option<SystemTime> {
        self.of(name).session_closed_at(name)
    }

    fn last_output_at(&self, name: &str) -> Option<SystemTime> {
        self.of(name).last_output_at(name)
    }

    fn server_alive(&self) -> Option<bool> {
        self.local.server_alive()
    }

    /// The daemon's socket only: the orphan sweep never kills a session of
    /// another Runner.
    fn list_pdo_sessions(&self) -> HashSet<String> {
        self.local.list_pdo_sessions()
    }

    fn pane_pids(&self, name: &str) -> Vec<u32> {
        self.local.pane_pids(name)
    }

    fn server_pid(&self) -> Option<u32> {
        self.local.server_pid()
    }

    fn capture(&self, name: &str) -> Option<String> {
        self.of(name).capture(name)
    }

    fn leave_copy_mode(&self, name: &str) {
        self.of(name).leave_copy_mode(name);
    }

    fn send_keys(&self, name: &str, text: &str) {
        self.of(name).send_keys(name, text);
    }

    fn paste(&self, name: &str, text: &str) {
        self.of(name).paste(name, text);
    }

    fn paste_without_enter(&self, name: &str, text: &str) -> bool {
        self.of(name).paste_without_enter(name, text)
    }

    fn press_enter(&self, name: &str) -> bool {
        self.of(name).press_enter(name)
    }

    fn send_keystroke(&self, name: &str, key: &pdo_harness::probes::Keystroke) -> bool {
        self.of(name).send_keystroke(name, key)
    }

    fn attach_argv(&self, name: &str, ignore_size: bool) -> Vec<String> {
        self.of(name).attach_argv(name, ignore_size)
    }

    fn attach_command(&self, name: &str) -> String {
        self.of(name).attach_command(name)
    }

    fn set_client_ignore_size(&self, client_pid: u32, ignore_size: bool) -> bool {
        self.local.set_client_ignore_size(client_pid, ignore_size)
    }
}
