//! [`Tmux`], the single path through which PDO touches tmux.

use std::collections::HashSet;
use std::path::Path;

/// How the process of a dead pane ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneExit {
    /// It exited with this code.
    Code(i32),
    /// A signal killed it.
    Signal(i32),
    /// tmux did not say.
    Unknown,
}

/// tmux, bound to the daemon's private socket (`tmux -L pdo-<port>`).
///
/// Implemented by `adapters::tmux::TmuxCli`; a use case test injects an
/// in-memory one. Every call is blocking (it runs `tmux`).
pub trait Tmux: Send + Sync {
    /// The socket every call is pinned to.
    fn socket(&self) -> &str;

    /// The `PATH` a new session runs with: the user's interactive `PATH`, the one
    /// the harness preflight resolved the binary on (#661, ADR-0055).
    fn session_path(&self) -> String;

    /// Whether a new session inherits `name` from the environment tmux hands
    /// it (the daemon's own, which started the server), set even to the empty
    /// string. What the core exports never overwrites such a choice.
    fn inherits_var(&self, name: &str) -> bool {
        std::env::var_os(name).is_some()
    }

    /// A new session running the bash `script`, then mouse mode on. The script
    /// never reaches an argv (it may export secrets): the adapter hands it to
    /// `bash` through a private file. `what` names the session kind in the
    /// error (`shell`, `resume`…).
    fn new_session(
        &self,
        name: &str,
        working_dir: &Path,
        script: &str,
        what: Option<&str>,
    ) -> anyhow::Result<()>;

    /// [`Self::new_session`], with `env` posed in the session's environment
    /// by the creation itself (`new-session -e`): there is no moment the
    /// session exists without it, and its first process inherits it. Read
    /// back with [`Self::session_env`]. No default: an adapter that drops
    /// it would make every Tentative's session look unmarked (ADR-0050 §2).
    fn new_session_with_env(
        &self,
        name: &str,
        working_dir: &Path,
        script: &str,
        what: Option<&str>,
        env: &[(&str, &str)],
    ) -> anyhow::Result<()>;

    /// The value of `var` in the session's environment, as its creation
    /// posed it ([`Self::new_session_with_env`]); `None` for a variable it
    /// does not hold, or a session gone.
    fn session_env(&self, name: &str, var: &str) -> Option<String>;

    /// Kill a session. Best-effort: an absent session is not an error.
    fn kill(&self, name: &str);

    /// Whether the session exists.
    fn session_exists(&self, name: &str) -> bool;

    /// When tmux closed the session, if it did on this server's watch: the
    /// session-death verdict of the liveness sweep comes up to one tick late,
    /// and this is the moment it actually died (FP of CORE-227). `None` for a
    /// live session, an unknown one, or a server that exited with it.
    fn session_closed_at(&self, _name: &str) -> Option<std::time::SystemTime> {
        None
    }

    /// When the session last wrote in its window (tmux's `window_activity`,
    /// to the second): the moment an agent last answered. `None` for a session
    /// gone, or tmux unreachable.
    fn last_output_at(&self, _name: &str) -> Option<std::time::SystemTime> {
        None
    }

    /// How the session's process ended, when tmux keeps its pane after the
    /// exit (a socket armed with `remain-on-exit`): `None` while the process
    /// runs, for a session gone, or on a socket that keeps no dead pane.
    fn pane_exit(&self, _name: &str) -> Option<PaneExit> {
        None
    }

    /// Whether the socket's server is alive at all (#234): `None` when the probe
    /// itself could not run, so absence is never read as a real "server gone".
    fn server_alive(&self) -> Option<bool>;

    /// Every `pdo-*` session on the socket.
    fn list_pdo_sessions(&self) -> HashSet<String>;

    /// The pids of the processes the session's panes run (ADR-0136: the
    /// trees a Ménage de fin de Run spares). Empty for a session gone, or
    /// an adapter that cannot tell.
    fn pane_pids(&self, _name: &str) -> Vec<u32> {
        Vec::new()
    }

    /// The pid of the socket's server, `None` when none runs or the adapter
    /// cannot tell: a Ménage de fin de Run never stops it.
    fn server_pid(&self) -> Option<u32> {
        None
    }

    /// The visible pane (ANSI escapes kept), `None` when the session is gone.
    fn capture(&self, name: &str) -> Option<String>;

    /// Take the session out of copy mode, where the wheel puts it and where
    /// keys are tmux commands instead of input: its screen goes back to the
    /// end. Best-effort, and nothing for a session that is not scrolled. The
    /// gestures below do it themselves; this one is for the keystrokes that
    /// reach the session through an attached client. No default: an adapter
    /// that drops it would lose what a person types after scrolling up.
    fn leave_copy_mode(&self, name: &str);

    /// Type `text` then Enter, as keystrokes, for a shell. Best-effort. Never
    /// for a harness agent: see `application::messages::send_message`.
    fn send_keys(&self, name: &str, text: &str);

    /// Hand `text` over as one bracketed paste, then Enter. Best-effort.
    fn paste(&self, name: &str, text: &str);

    /// Hand `text` over as one bracketed paste, **without** Enter: it waits in
    /// the session's input. Each call uses a buffer of its own, so concurrent
    /// pastes never mix. `false` when tmux refused the buffer or the paste.
    fn paste_without_enter(&self, name: &str, text: &str) -> bool;

    /// Press Enter in the session, as a person submitting what its input
    /// holds. `false` when tmux refused it.
    fn press_enter(&self, name: &str) -> bool;

    /// Press one key, or type one text literally, in the session — a person's
    /// keystroke in a TUI dialog (CORE-366: the answer to a native question).
    /// `false` when tmux refused it.
    fn send_keystroke(&self, name: &str, key: &pdo_harness::probes::Keystroke) -> bool;

    /// The argv that attaches a client to the session from a terminal: the PTY
    /// bridge runs it, `ignore_size` for a spectator (#867, ADR-0075).
    fn attach_argv(&self, name: &str, ignore_size: bool) -> Vec<String>;

    /// The same attach as one shell command line, for an OS terminal window.
    /// Always on the daemon's private socket, or the pop-out reaches another
    /// daemon's tmux server.
    fn attach_command(&self, name: &str) -> String;

    /// Flip `ignore-size` on the client run by `client_pid`. `false` when that
    /// client is not listed (yet) or tmux refused.
    fn set_client_ignore_size(&self, client_pid: u32, ignore_size: bool) -> bool;
}
