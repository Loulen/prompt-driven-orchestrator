//! A `tmux` in front of the real one, which takes its time to create a session
//! (CORE-679): the liveness sweep then lands inside the window where a node's
//! `node_started` is logged and its session does not exist yet.
//!
//! It is found first on the `PATH` of this process, so by the daemon under
//! test, and hands every call over to the real `tmux`. Only `new-session`
//! waits, and only on the socket of a daemon that asked for it
//! ([`slow_sessions`]): the other tests of the process see nothing.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use super::{ensure_pdo_on_path, TestDaemon};

/// Every session creation of one daemon waits, for as long as this lives.
#[must_use = "the creations are quick again as soon as it is dropped"]
pub struct SlowSessions {
    delay: PathBuf,
}

impl SlowSessions {
    /// How many times `session` was created, slowly, whatever became of it
    /// since: a late session is known to have come before its end is asserted.
    pub fn created(&self, session: &str) -> usize {
        std::fs::read_to_string(created_log(&self.delay)).map_or(0, |log| {
            log.lines()
                .filter(|args| args.split(' ').any(|arg| arg == session))
                .count()
        })
    }
}

impl Drop for SlowSessions {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.delay);
        let _ = std::fs::remove_file(created_log(&self.delay));
    }
}

/// Where the slow `tmux` writes the arguments of each creation it made.
fn created_log(delay: &Path) -> PathBuf {
    let mut log = delay.as_os_str().to_owned();
    log.push(".created");
    log.into()
}

/// From now on, `daemon` waits `delay` before each session it creates.
pub fn slow_sessions(daemon: &TestDaemon, delay: Duration) -> SlowSessions {
    let file = tmux_dir().join(daemon.tmux_socket());
    let _ = std::fs::remove_file(created_log(&file));
    std::fs::write(&file, delay.as_secs_f64().to_string()).unwrap();
    SlowSessions { delay: file }
}

/// The folder of the slow `tmux`, first on the `PATH` from the first call on:
/// call it before the daemon starts, which then never sees its `PATH` change.
/// Shared by the test processes, each socket being one daemon's: nothing piles
/// up. A creation whose test ended while it waited creates nothing: its
/// daemon's tmux server is gone, and it would start another nobody stops.
pub fn tmux_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        // Before this change of the `PATH`, never during it; and the first daemon of a
        // process sets the `PATH` of every session (`harness_probe_path`).
        ensure_pdo_on_path();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let real = std::env::split_paths(&path)
            .map(|dir| dir.join("tmux"))
            .find(|tmux| tmux.is_file())
            .expect("tmux is on the PATH");
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("slow-tmux");
        std::fs::create_dir_all(&dir).unwrap();
        let script = format!(
            r#"#!/usr/bin/env bash
# tmux -L <socket> new-session ...
delay='{dir}'/"$2"
case " $* " in *' new-session '*)
  if [ -f "$delay" ]; then
    sleep "$(cat "$delay")"
    {{ [ -f "$delay" ] && kill -0 "$PPID" 2>/dev/null; }} || exit 1
    '{real}' "$@" || exit
    printf '%s\n' "$(printf '%s ' "$@" | tr '\n' ' ')" >> "$delay.created"
    exit 0
  fi ;;
esac
exec '{real}' "$@"
"#,
            dir = dir.display(),
            real = real.display()
        );
        // Written aside then renamed: another test process may be running it.
        let draft = dir.join(format!("draft-{}", std::process::id()));
        std::fs::write(&draft, script).unwrap();
        std::fs::set_permissions(&draft, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::rename(&draft, dir.join("tmux")).unwrap();
        let dirs = std::iter::once(dir.clone()).chain(std::env::split_paths(&path));
        std::env::set_var("PATH", std::env::join_paths(dirs).unwrap());
        dir
    })
}
