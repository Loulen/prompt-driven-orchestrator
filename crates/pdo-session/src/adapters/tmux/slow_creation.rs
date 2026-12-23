//! A debug seam (CORE-679): a [`Tmux`] whose session creation takes longer,
//! so a test or a Feature Path can put the liveness sweep inside the window
//! where a node's session is reserved and not created yet. Armed in
//! production only by `PDO_DEBUG_SESSION_CREATE_DELAY_MS`.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::application::ports::{PaneExit, Tmux};

/// `inner`, sleeping `delay` before each session creation.
pub struct SlowCreation {
    inner: Arc<dyn Tmux>,
    delay: Duration,
}

impl SlowCreation {
    pub fn new(inner: Arc<dyn Tmux>, delay: Duration) -> Self {
        Self { inner, delay }
    }
}

impl Tmux for SlowCreation {
    fn socket(&self) -> &str {
        self.inner.socket()
    }
    fn session_path(&self) -> String {
        self.inner.session_path()
    }
    fn inherits_var(&self, name: &str) -> bool {
        self.inner.inherits_var(name)
    }
    fn new_session(
        &self,
        name: &str,
        working_dir: &Path,
        script: &str,
        what: Option<&str>,
    ) -> anyhow::Result<()> {
        std::thread::sleep(self.delay);
        self.inner.new_session(name, working_dir, script, what)
    }
    fn new_session_with_env(
        &self,
        name: &str,
        working_dir: &Path,
        script: &str,
        what: Option<&str>,
        env: &[(&str, &str)],
    ) -> anyhow::Result<()> {
        std::thread::sleep(self.delay);
        self.inner
            .new_session_with_env(name, working_dir, script, what, env)
    }
    fn session_env(&self, name: &str, var: &str) -> Option<String> {
        self.inner.session_env(name, var)
    }
    fn kill(&self, name: &str) {
        self.inner.kill(name)
    }
    fn session_exists(&self, name: &str) -> bool {
        self.inner.session_exists(name)
    }
    fn session_closed_at(&self, name: &str) -> Option<SystemTime> {
        self.inner.session_closed_at(name)
    }
    fn last_output_at(&self, name: &str) -> Option<SystemTime> {
        self.inner.last_output_at(name)
    }
    fn pane_exit(&self, name: &str) -> Option<PaneExit> {
        self.inner.pane_exit(name)
    }
    fn server_alive(&self) -> Option<bool> {
        self.inner.server_alive()
    }
    fn list_pdo_sessions(&self) -> HashSet<String> {
        self.inner.list_pdo_sessions()
    }
    fn pane_pids(&self, name: &str) -> Vec<u32> {
        self.inner.pane_pids(name)
    }
    fn server_pid(&self) -> Option<u32> {
        self.inner.server_pid()
    }
    fn capture(&self, name: &str) -> Option<String> {
        self.inner.capture(name)
    }
    fn send_keys(&self, name: &str, text: &str) {
        self.inner.send_keys(name, text)
    }
    fn paste(&self, name: &str, text: &str) {
        self.inner.paste(name, text)
    }
    fn paste_without_enter(&self, name: &str, text: &str) -> bool {
        self.inner.paste_without_enter(name, text)
    }
    fn press_enter(&self, name: &str) -> bool {
        self.inner.press_enter(name)
    }
    fn send_keystroke(&self, name: &str, key: &pdo_harness::probes::Keystroke) -> bool {
        self.inner.send_keystroke(name, key)
    }
    fn attach_argv(&self, name: &str, ignore_size: bool) -> Vec<String> {
        self.inner.attach_argv(name, ignore_size)
    }
    fn attach_command(&self, name: &str) -> String {
        self.inner.attach_command(name)
    }
    fn set_client_ignore_size(&self, client_pid: u32, ignore_size: bool) -> bool {
        self.inner.set_client_ignore_size(client_pid, ignore_size)
    }
}
