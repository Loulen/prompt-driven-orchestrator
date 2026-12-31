//! The sessions of a provided Runner as the session context drives tmux: a
//! [`Tmux`] whose every gesture is a request on the link, and whose liveness
//! is the heartbeat's cache. The session context's use cases (a message to an
//! agent, the text of a terminal, the lift of a declared wait, the frozen
//! pane of a reap) run on it unchanged.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Weak;
use std::time::{Instant, SystemTime};

use anyhow::bail;
use pdo_session::application::ports::Tmux;
use tracing::{debug, warn};

use super::RemoteRunner;
use crate::domain::contract::{RunnerRequest, SessionOp};

/// tmux on a provided Runner.
pub struct RemoteTmux {
    pub(super) runner: Weak<RemoteRunner>,
    pub(super) socket: String,
}

impl RemoteTmux {
    fn op(&self, session: &str, op: SessionOp) -> Option<serde_json::Value> {
        let runner = self.runner.upgrade()?;
        // A lost Runner was logged once, where it was declared lost: a pane read
        // every two seconds must not repeat it as a WARN per read (CORE-405).
        if runner.state().lost.is_some() {
            debug!(
                "session {session} on Runner `{}`: lost, nothing sent",
                runner.name
            );
            return None;
        }
        let timeout = runner
            .wiring
            .timeouts
            .probe
            .max(std::time::Duration::from_secs(10));
        match runner.request(
            RunnerRequest::Session {
                session: session.to_string(),
                op,
            },
            timeout,
        ) {
            Ok(value) => Some(value),
            Err(e) => {
                warn!("session {session} on Runner `{}`: {e:#}", runner.name);
                None
            }
        }
    }

    fn flag(&self, session: &str, op: SessionOp) -> bool {
        self.op(session, op)
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }
}

impl RemoteTmux {
    /// Stop `session` only if it still runs the Tentative `attempt`, decided
    /// on the Runner itself ([`SessionOp::StopDeclared`]): whether it was.
    pub(super) fn stop_declared(&self, session: &str, attempt: Option<u32>) -> bool {
        let stopped = self.flag(session, SessionOp::StopDeclared { attempt });
        if stopped {
            if let Some(runner) = self.runner.upgrade() {
                let mut state = runner.state();
                match attempt {
                    Some(attempt) => state.probes.stopped_tentative(session, attempt),
                    None => state.probes.killed(session),
                }
            }
        }
        stopped
    }
}

impl RemoteRunner {
    /// Send the stop of `session` (`send`, which says whether the Runner
    /// answered it): a report the Runner wrote before it does not bring the
    /// session back, whether it is read before the answer or after
    /// (CORE-727).
    pub(super) fn stopping(&self, session: &str, send: impl FnOnce() -> bool) {
        self.state().probes.stopping(session, Instant::now());
        let confirmed = send();
        self.state()
            .probes
            .stop_answered(session, confirmed, Instant::now());
    }
}

impl Tmux for RemoteTmux {
    fn socket(&self) -> &str {
        &self.socket
    }

    fn session_path(&self) -> String {
        String::new()
    }

    fn new_session(
        &self,
        name: &str,
        _working_dir: &Path,
        _script: &str,
        _what: Option<&str>,
    ) -> anyhow::Result<()> {
        bail!("session {name} belongs to a Run on another Runner: it is launched there")
    }

    fn new_session_with_env(
        &self,
        name: &str,
        working_dir: &Path,
        script: &str,
        what: Option<&str>,
        _env: &[(&str, &str)],
    ) -> anyhow::Result<()> {
        self.new_session(name, working_dir, script, what)
    }

    /// Read on the Runner itself, by its launch: the daemon never asks.
    fn session_env(&self, _name: &str, _var: &str) -> Option<String> {
        None
    }

    fn kill(&self, name: &str) {
        if let Some(runner) = self.runner.upgrade() {
            runner.stopping(name, || self.op(name, SessionOp::Kill).is_some());
        }
    }

    /// Unknown (no recent heartbeat) is never a death.
    fn session_exists(&self, name: &str) -> bool {
        self.runner.upgrade().is_some_and(|runner| {
            runner
                .state()
                .probes
                .alive(name, Instant::now())
                .unwrap_or(true)
        })
    }

    fn session_closed_at(&self, name: &str) -> Option<SystemTime> {
        self.runner.upgrade()?.state().probes.closed_at(name)
    }

    fn last_output_at(&self, name: &str) -> Option<SystemTime> {
        self.runner.upgrade()?.state().probes.last_output_at(name)
    }

    fn server_alive(&self) -> Option<bool> {
        let runner = self.runner.upgrade()?;
        let state = runner.state();
        state.probes.fresh(Instant::now()).then_some(true)
    }

    fn list_pdo_sessions(&self) -> HashSet<String> {
        HashSet::new()
    }

    fn capture(&self, name: &str) -> Option<String> {
        self.op(name, SessionOp::Capture)
            .and_then(|v| v.as_str().map(String::from))
    }

    /// Nothing to ask: the Runner does it itself, before the keystrokes of a
    /// terminal and before each gesture below.
    fn leave_copy_mode(&self, _name: &str) {}

    fn send_keys(&self, name: &str, text: &str) {
        let _ = self.op(
            name,
            SessionOp::SendKeys {
                text: text.to_string(),
            },
        );
    }

    fn paste(&self, name: &str, text: &str) {
        let _ = self.op(
            name,
            SessionOp::Paste {
                text: text.to_string(),
            },
        );
    }

    fn paste_without_enter(&self, name: &str, text: &str) -> bool {
        self.flag(
            name,
            SessionOp::PasteWithoutEnter {
                text: text.to_string(),
            },
        )
    }

    fn press_enter(&self, name: &str) -> bool {
        self.flag(name, SessionOp::PressEnter)
    }

    fn send_keystroke(&self, name: &str, key: &pdo_harness::probes::Keystroke) -> bool {
        use pdo_harness::probes::Keystroke;
        let op = match key {
            Keystroke::Key(key) => SessionOp::SendKey {
                key: key.to_string(),
            },
            Keystroke::Text(text) => SessionOp::TypeText { text: text.clone() },
        };
        self.flag(name, op)
    }

    /// Never run: the PTY bridge opens such a session's terminal through its
    /// Runner. An attach of it here would say so.
    fn attach_argv(&self, name: &str, _ignore_size: bool) -> Vec<String> {
        vec![
            "sh".into(),
            "-c".into(),
            format!("echo 'session {name} runs on another Runner'"),
        ]
    }

    fn attach_command(&self, name: &str) -> String {
        format!("echo 'session {name} runs on another Runner'")
    }

    fn set_client_ignore_size(&self, _client_pid: u32, _ignore_size: bool) -> bool {
        false
    }
}
