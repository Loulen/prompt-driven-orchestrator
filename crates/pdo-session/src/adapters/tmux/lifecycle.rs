//! Session lifecycle and inventory: create, kill, probe, list, capture.

use std::collections::HashSet;
use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use super::launch_file::LaunchFile;
use super::tmux;
use crate::application::ports::PaneExit;

/// How long a creation is asked again of a server that is closing: a safety
/// limit, since a close lasts milliseconds. With the wait for the script to be
/// read, it stays under the launch bound of a Runner.
const CLOSING_SERVER_DEADLINE: Duration = Duration::from_secs(5);

/// The pause before asking again.
const CLOSING_SERVER_PAUSE: Duration = Duration::from_millis(50);

/// `new-session -d -s <name> -c <working_dir> exec bash <file>`, where the file
/// holds `script` ([`LaunchFile`]): the values the script exports never reach
/// an argv. Then mouse mode on so that wheel events are forwarded as
/// mouse-report escape sequences instead of being silently dropped, and the
/// status line off. `what`
/// names the session kind in the error. The file is gone when this returns.
/// `dead_pane_grace` arms `remain-on-exit` on the server in the same tmux
/// command as the session, so that no exit, however quick, escapes it, and
/// has the session write its script's exit status down ([`exit_option`]):
/// tmux may close a pane before it learns its process's status. The session
/// closes its own dead pane once the grace is over (a `pane-died` hook would
/// not: tmux skips it when it lost the status).
pub(super) fn new_session(
    socket: &str,
    name: &str,
    working_dir: &Path,
    script: &str,
    what: Option<&str>,
    env: &[(&str, &str)],
    dead_pane_grace: Option<Duration>,
) -> Result<()> {
    let label = what.map(|w| format!(" ({w})")).unwrap_or_default();
    let launch = LaunchFile::write(script)
        .with_context(|| format!("failed to write the launch file{label}"))?;
    // A session of the same name that closed before (a relaunched iteration)
    // left its closing time: this one has not closed. No server yet: no-op.
    // A session of that name still alive keeps its own: this creation fails
    // on it (`duplicate session`) and is no reason to erase what it wrote.
    let alive = tmux(socket)
        .args(["has-session", "-t", &format!("={name}")])
        .output()
        .is_ok_and(|o| o.status.success());
    if !alive {
        let _ = tmux(socket)
            .args(["set-option", "-gu", &closed_option(name)])
            .output();
        if dead_pane_grace.is_some() {
            forget_exit(socket, name);
        }
    }
    let mut command = tmux(socket);
    if dead_pane_grace.is_some() {
        command.args(["set-option", "-g", "remain-on-exit", "on", ";"]);
    }
    command.args(["new-session", "-d", "-s", name]);
    for (var, value) in env {
        command.arg("-e").arg(format!("{var}={value}"));
    }
    command
        .arg("-c")
        .arg(working_dir)
        .arg(match dead_pane_grace {
            Some(grace) => launch.command_telling_its_exit(socket, &exit_option(name), grace),
            None => launch.command(),
        });
    let output = create_past_a_closing_server(&mut command, &launch, name)
        .with_context(|| format!("failed to run tmux new-session{label}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("tmux new-session{label} failed: {stderr}");
    }
    if !launch.await_read() {
        // The session never ran its script: nothing of it may stay up.
        let _ = tmux(socket).args(["kill-session", "-t", name]).output();
        anyhow::bail!("tmux new-session{label}: the session never read its launch file");
    }

    let _ = tmux(socket)
        .args(["set-option", "-t", name, "mouse", "on"])
        .output();
    // The PDO terminal shows the pane alone: without a `~/.tmux.conf`, tmux's
    // status line took its last row and named a session nobody chose.
    let _ = tmux(socket)
        .args(["set-option", "-t", name, "status", "off"])
        .output();
    record_closings(socket);
    Ok(())
}

/// Run `command`, the `new-session` of `name`, again as long as it meets a
/// server that is closing: tmux exits with its last session, and a client can
/// still connect to it meanwhile. Only while the launch file is unread: once
/// read, the session did start, and its script must not run twice.
fn create_past_a_closing_server(
    command: &mut Command,
    launch: &LaunchFile,
    name: &str,
) -> std::io::Result<Output> {
    let start = Instant::now();
    loop {
        let output = command.output()?;
        if output.status.success()
            || !server_was_closing(&String::from_utf8_lossy(&output.stderr))
            || !launch.is_unread()
            || start.elapsed() >= CLOSING_SERVER_DEADLINE
        {
            return Ok(output);
        }
        tracing::warn!("tmux was closing when session {name} was created: asking again");
        std::thread::sleep(CLOSING_SERVER_PAUSE);
    }
}

/// Whether tmux's client lost its server without a word, as when it connects
/// while the server closes. `server exited` alone is a server stopped on
/// purpose.
fn server_was_closing(stderr: &str) -> bool {
    stderr.contains("server exited unexpectedly")
}

/// The server-wide `session-closed` hook slot PDO owns: an index of its own, so
/// a hook the user set on the bare `session-closed` is never replaced.
const CLOSED_HOOK: &str = "session-closed[71]";

/// The global user option that holds when `session` closed, in Unix seconds
/// (`date +%s`: the same on GNU and BSD `date`, unlike a millisecond format).
fn closed_option(session: &str) -> String {
    format!("@pdo-closed-{session}")
}

/// Arm the hook that writes down when each session of the server closes
/// ([`session_closed_at`]). Idempotent: it rewrites the same slot, so arming it
/// on every new session is what keeps it on a server started afresh.
///
/// `#{q:…}` escapes the session name for the shell `run-shell` hands the line
/// to: a node id is the pipeline author's, and must never run as a command.
/// The time is lost when the closing session was the server's last one: tmux
/// exits with it (the sweep then tells a bound, see `pdo-run`'s `assess`).
fn record_closings(socket: &str) {
    let command = format!(
        "run-shell -b 'tmux -L {socket} set-option -g {} \"$(date +%s)\"'",
        closed_option("#{q:hook_session_name}")
    );
    let _ = tmux(socket)
        .args(["set-hook", "-g", CLOSED_HOOK, &command])
        .output();
}

/// When tmux closed `session_name`, as written down by [`record_closings`];
/// `None` while it lives, for a session it never saw, or once its server exited.
pub(super) fn session_closed_at(socket: &str, session_name: &str) -> Option<std::time::SystemTime> {
    let output = tmux(socket)
        .args(["show-options", "-gqv", &closed_option(session_name)])
        .output()
        .ok()?;
    let secs: u64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .ok()?;
    Some(std::time::UNIX_EPOCH + Duration::from_secs(secs))
}

/// When the session's window last had output (`#{window_activity}`, seconds
/// since the epoch): tmux updates it on every write of the pane, whatever the
/// `monitor-activity` option says.
pub(super) fn last_output_at(socket: &str, session_name: &str) -> Option<std::time::SystemTime> {
    let output = tmux(socket)
        .args([
            "display-message",
            "-p",
            "-t",
            session_name,
            "#{window_activity}",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let secs: u64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .ok()?;
    Some(std::time::UNIX_EPOCH + Duration::from_secs(secs))
}

/// The global user option where a session that keeps its dead pane writes
/// its script's exit status.
fn exit_option(session: &str) -> String {
    format!("@pdo-exit-{session}")
}

/// Drop the exit status `session` wrote down ([`exit_option`]): before a
/// session of its name starts, and once it is killed.
pub(super) fn forget_exit(socket: &str, session: &str) {
    let _ = tmux(socket)
        .args(["set-option", "-gu", &exit_option(session)])
        .output();
}

/// How the process of `session_name`'s pane ended, when its pane is dead
/// (`remain-on-exit`); `None` while it runs or once the session is gone.
/// tmux's own status first, else the one the session wrote down.
pub(super) fn pane_exit(socket: &str, session_name: &str) -> Option<PaneExit> {
    match pane_exit_by_tmux(socket, session_name)? {
        PaneExit::Unknown => Some(written_exit(socket, session_name).unwrap_or(PaneExit::Unknown)),
        exit => Some(exit),
    }
}

/// The exit status `session_name` wrote down ([`exit_option`]).
fn written_exit(socket: &str, session_name: &str) -> Option<PaneExit> {
    let output = tmux(socket)
        .args(["show-options", "-gqv", &exit_option(session_name)])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .ok()
        .map(PaneExit::Code)
}

fn pane_exit_by_tmux(socket: &str, session_name: &str) -> Option<PaneExit> {
    let output = tmux(socket)
        .args([
            "display-message",
            "-p",
            "-t",
            session_name,
            "#{pane_dead}|#{pane_dead_status}|#{pane_dead_signal}",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    parse_pane_exit(&String::from_utf8_lossy(&output.stdout))
}

/// `#{pane_dead}|#{pane_dead_status}|#{pane_dead_signal}`, read.
fn parse_pane_exit(line: &str) -> Option<PaneExit> {
    let mut fields = line.trim().split('|');
    if fields.next()? != "1" {
        return None;
    }
    let number = |f: Option<&str>| f.and_then(|v| v.trim().parse::<i32>().ok());
    let status = number(fields.next());
    let signal = number(fields.next());
    Some(match (status, signal) {
        (_, Some(signal)) => PaneExit::Signal(signal),
        (Some(code), None) => PaneExit::Code(code),
        (None, None) => PaneExit::Unknown,
    })
}

/// Capture the visible pane content (with ANSI escapes) for a session.
/// Returns `None` if the session doesn't exist or capture fails.
pub(super) fn capture(socket: &str, session_name: &str) -> Option<String> {
    let output = tmux(socket)
        .args(["capture-pane", "-pe", "-S", "-1000", "-t", session_name])
        .output()
        .ok()?;

    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        None
    }
}

/// Kill a tmux session. Best-effort — does not fail if the session is absent.
pub(super) fn kill(socket: &str, session_name: &str) {
    let _ = tmux(socket)
        .args(["kill-session", "-t", session_name])
        .output();
}

/// `var` in the environment of `session_name`
/// (`show-environment -t <session> <var>`): `None` when the session does not
/// hold it (tmux answers `unknown variable`, or `-VAR` for one removed) or is
/// gone.
pub(super) fn session_env(socket: &str, session_name: &str, var: &str) -> Option<String> {
    let output = tmux(socket)
        .args(["show-environment", "-t", session_name, var])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    String::from_utf8_lossy(&output.stdout)
        .trim_end()
        .strip_prefix(&format!("{var}="))
        .map(String::from)
}

/// Check whether a tmux session exists.
pub(super) fn session_exists(socket: &str, session_name: &str) -> bool {
    tmux(socket)
        .args(["has-session", "-t", session_name])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Check whether the tmux *server* for this socket is alive at all (#234).
///
/// `tmux -L <socket> ls` exits non-zero ("no server running on …") once the
/// socket's server is gone. This is the single most discriminating fact when a
/// node's session is found dead: a dead server means the whole socket collapsed
/// and *every* session under it died at once (e.g. an external `kill <pid>` of
/// the server process), not just this one node — see the session-death
/// diagnostics of the stale detector.
///
/// `Some(true)` = server alive, `Some(false)` = server gone, `None` = the
/// `tmux` probe itself could not be run (so absence is never read as a real
/// "server gone").
pub(super) fn server_alive(socket: &str) -> Option<bool> {
    tmux(socket)
        .args(["ls"])
        .output()
        .map(|o| o.status.success())
        .ok()
}

/// The pids of the processes the panes of a session run.
pub(super) fn pane_pids(socket: &str, session_name: &str) -> Vec<u32> {
    let Ok(output) = tmux(socket)
        .args([
            "list-panes",
            "-s",
            "-t",
            &format!("={session_name}"),
            "-F",
            "#{pane_pid}",
        ])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect()
}

/// The pid of the socket's server; `None` when none runs.
pub(super) fn server_pid(socket: &str) -> Option<u32> {
    let output = tmux(socket)
        .args(["display-message", "-p", "#{pid}"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}

/// List all tmux sessions whose name starts with `pdo-`, on the given socket.
/// Returns a set of session names.
pub(super) fn list_pdo_sessions(socket: &str) -> HashSet<String> {
    let output = match tmux(socket).args(["ls", "-F", "#{session_name}"]).output() {
        Ok(o) if o.status.success() => o,
        _ => return HashSet::new(),
    };

    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.starts_with("pdo-"))
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_closing_server_is_worth_another_attempt() {
        assert!(server_was_closing("server exited unexpectedly\n"));
        for other in [
            "duplicate session: x\n",
            "server exited\n",
            "no server running on /tmp/tmux-1000/pdo\n",
            "error connecting to /tmp/tmux-1000/pdo (Permission denied)\n",
            "",
        ] {
            assert!(!server_was_closing(other), "{other:?}");
        }
    }

    #[test]
    fn a_dead_pane_tells_its_exit_code_or_its_signal_a_live_one_nothing() {
        assert_eq!(parse_pane_exit("1|3|\n"), Some(PaneExit::Code(3)));
        assert_eq!(parse_pane_exit("1||9\n"), Some(PaneExit::Signal(9)));
        assert_eq!(parse_pane_exit("1||\n"), Some(PaneExit::Unknown));
        assert_eq!(parse_pane_exit("0||\n"), None);
        assert_eq!(parse_pane_exit(""), None);
    }
}
