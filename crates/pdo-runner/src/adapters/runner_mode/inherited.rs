//! The sessions a previous `pdo runner` process left on this one's root
//! (ADR-0133): stopped before the link opens, and counted, so the provider
//! can prove the loss of the previous process.
//!
//! Each `pdo runner` runs its sessions on a tmux socket of its own
//! (`pdo-<port>`, its relay's port, drawn at its start). A process killed
//! without stopping (`SIGKILL`, a crash) leaves that server and its agents
//! running. A new process finds them by their working directory: every
//! session of a `pdo-*` socket of the user whose directory is under its root.

use std::path::{Path, PathBuf};
use std::process::Command;

use tracing::{info, warn};

/// The prefix of the sockets PDO's tmux servers listen on.
const SOCKET_PREFIX: &str = "pdo-";

/// Where tmux keeps the sockets of the user `uid`: `$TMUX_TMPDIR` (else
/// `/tmp`), then `tmux-<uid>`.
pub(super) fn socket_dir(tmux_tmpdir: Option<PathBuf>, uid: u32) -> PathBuf {
    tmux_tmpdir
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(format!("tmux-{uid}"))
}

/// The sessions of `listed` (`<name>\t<path>` per line, as
/// `list-sessions -F` prints them) whose working directory is under `root`;
/// `None` when a line cannot be read: a session left unread is no proof.
pub(super) fn sessions_under(listed: &str, root: &Path) -> Option<Vec<String>> {
    let mut sessions = Vec::new();
    for line in listed.lines().filter(|line| !line.is_empty()) {
        let (name, path) = line.split_once('\t')?;
        if Path::new(path).starts_with(root) {
            sessions.push(name.to_string());
        }
    }
    Some(sessions)
}

/// Stop every session a previous process left under `root` (on any `pdo-*`
/// socket: a relay port a killed process used may be this one's now): how
/// many were stopped, `None` when one could not be: no proof then.
pub(super) fn stop_inherited_sessions(root: &Path) -> Option<u32> {
    stop_inherited_sessions_without(root, &["TMUX"])
}

/// [`stop_inherited_sessions`], the variables `dropped` left out of the
/// environment of the tmux that lists the sessions (`TMUX`, from which tmux
/// guesses UTF-8: `-u` is then the only one at play).
fn stop_inherited_sessions_without(root: &Path, dropped: &[&str]) -> Option<u32> {
    let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let dir = socket_dir(
        std::env::var_os("TMUX_TMPDIR").map(PathBuf::from),
        pdo_sandbox::adapters::host::host_uid(),
    );
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Some(0);
    };
    let mut stopped = 0;
    let mut failed = false;
    for entry in entries.flatten() {
        let socket = entry.file_name().to_string_lossy().to_string();
        if !socket.starts_with(SOCKET_PREFIX) {
            continue;
        }
        // A socket file no server listens on any more (a process gone, a
        // test's) holds nothing: skipped without a tmux to spawn. A machine
        // keeps hundreds of them, and a tmux each delayed the Runner's start.
        if !server_listens(&entry.path()) {
            continue;
        }
        // Without a UTF-8 locale (a service started without `LANG`), tmux
        // rewrites the tab and every non-ASCII byte of a path as `_`: `-u`
        // forces UTF-8. The locale itself is kept: a tmux that finds no
        // UTF-8 locale to fall back on refuses to start.
        let mut list = Command::new("tmux");
        for variable in dropped {
            list.env_remove(variable);
        }
        let listed = list
            .args([
                "-u",
                "-L",
                &socket,
                "list-sessions",
                "-F",
                "#{session_name}\t#{session_path}",
            ])
            .output();
        let Ok(listed) = listed else { continue };
        if !listed.status.success() {
            // No server behind the socket: nothing left there. Any other
            // failure leaves its sessions unread: no proof.
            let error = String::from_utf8_lossy(&listed.stderr);
            if !no_server(&error) {
                warn!("the sessions of the socket {socket} could not be listed ({}): no proof of the previous Runner process' loss", error.trim());
                failed = true;
            }
            continue;
        }
        let listed = String::from_utf8_lossy(&listed.stdout);
        let (Some(mut sessions), Some(canonical_sessions)) = (
            sessions_under(&listed, root),
            sessions_under(&listed, &canonical),
        ) else {
            warn!("the sessions of the socket {socket} could not be read: no proof of the previous Runner process' loss");
            failed = true;
            continue;
        };
        sessions.extend(canonical_sessions);
        sessions.sort();
        sessions.dedup();
        for session in sessions {
            let killed = Command::new("tmux")
                .args(["-L", &socket, "kill-session", "-t", &format!("={session}")])
                .status();
            match killed {
                Ok(status) if status.success() => {
                    info!("stopped the session `{session}` a previous Runner process left (socket {socket})");
                    stopped += 1;
                }
                _ => {
                    warn!("the session `{session}` a previous Runner process left (socket {socket}) could not be stopped");
                    failed = true;
                }
            }
        }
    }
    (!failed).then_some(stopped)
}

/// Whether a server may listen on the socket at `path`: not when connecting
/// to it is refused or it is gone. Any other answer is left to tmux.
fn server_listens(path: &Path) -> bool {
    match std::os::unix::net::UnixStream::connect(path) {
        Ok(_) => true,
        Err(e) => !matches!(
            e.kind(),
            std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound
        ),
    }
}

/// Whether tmux's `error` says no server listens on the socket (a stale
/// socket file, or none).
fn no_server(error: &str) -> bool {
    error.contains("no server running") || error.contains("error connecting to")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sockets_are_where_tmux_keeps_them() {
        assert_eq!(socket_dir(None, 1000), PathBuf::from("/tmp/tmux-1000"));
        assert_eq!(
            socket_dir(Some(PathBuf::from("/run/t")), 7),
            PathBuf::from("/run/t/tmux-7")
        );
        assert_eq!(
            socket_dir(Some(PathBuf::new()), 7),
            PathBuf::from("/tmp/tmux-7")
        );
    }

    #[test]
    fn only_the_sessions_under_the_root_are_inherited() {
        let listed = "pdo-run-a-w-1\t/home/r/.pdo/runner/run-a/worktree\n\
                      hosted-1\t/home/r/projects/x\n\
                      pdo-run-b-w-1\t/home/r/.pdo/runner-b/run-b\n";
        assert_eq!(
            sessions_under(listed, Path::new("/home/r/.pdo/runner")),
            Some(vec!["pdo-run-a-w-1".to_string()])
        );
    }

    #[test]
    fn only_a_socket_without_server_is_empty_any_other_failure_is_no_proof() {
        assert!(no_server("no server running on /tmp/tmux-1000/pdo-1"));
        assert!(no_server(
            "error connecting to /tmp/tmux-1000/pdo-1 (No such file or directory)"
        ));
        assert!(!no_server(
            "need UTF-8 locale (LC_CTYPE) but have ANSI_X3.4-1968"
        ));
    }

    #[test]
    fn a_socket_file_whose_server_is_gone_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("pdo-live");
        let _listener = std::os::unix::net::UnixListener::bind(&live).unwrap();
        assert!(server_listens(&live));
        let dead = dir.path().join("pdo-dead");
        drop(std::os::unix::net::UnixListener::bind(&dead).unwrap());
        assert!(dead.exists());
        assert!(!server_listens(&dead));
        assert!(!server_listens(&dir.path().join("pdo-none")));
    }

    #[test]
    fn a_line_that_cannot_be_read_is_no_proof() {
        // What tmux prints without a UTF-8 locale and without `-u`.
        let listed = "pdo-run-a-w-1_/home/r/.pdo/runner/run-a/worktree\n";
        assert_eq!(
            sessions_under(listed, Path::new("/home/r/.pdo/runner")),
            None
        );
    }

    #[test]
    fn a_session_left_on_another_socket_under_the_root_is_stopped_and_counted() {
        if Command::new("tmux").arg("-V").output().is_err() {
            return;
        }
        // A non-ASCII root: what tmux mangles without a UTF-8 locale.
        let root = tempfile::Builder::new()
            .prefix("racine-é")
            .tempdir()
            .unwrap();
        let other = tempfile::tempdir().unwrap();
        let socket = format!("pdo-inherited-test-{}", std::process::id());
        let start = |name: &str, dir: &Path| {
            Command::new("tmux")
                .args(["-L", &socket, "new-session", "-d", "-s", name, "-c"])
                .arg(dir)
                .arg("sleep 600")
                .status()
                .unwrap()
        };
        assert!(start("orphan", root.path()).success());
        assert!(start("elsewhere", other.path()).success());

        // Without a locale, nor `TMUX`: as a service started without `LANG`.
        let without_locale = ["TMUX", "LANG", "LC_ALL", "LC_CTYPE"];
        assert_eq!(
            stop_inherited_sessions_without(root.path(), &without_locale),
            Some(1)
        );
        let left = Command::new("tmux")
            .args(["-L", &socket, "list-sessions", "-F", "#{session_name}"])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&left.stdout).trim(), "elsewhere");
        // Nothing left the second time.
        assert_eq!(stop_inherited_sessions(root.path()), Some(0));
        let _ = Command::new("tmux")
            .args(["-L", &socket, "kill-server"])
            .status();
    }
}
