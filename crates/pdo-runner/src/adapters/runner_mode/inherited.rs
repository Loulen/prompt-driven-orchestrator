//! The sessions a previous `pdo runner` process left on this one's root
//! (ADR-0133): stopped before the link opens, and counted, so the provider
//! can prove the loss of the previous process.
//!
//! Each `pdo runner` runs its sessions on a tmux socket of its own
//! (`pdo-<port>`, its relay's port, drawn at its start). A process killed
//! without stopping (`SIGKILL`, a crash) leaves that server and its agents
//! running. A new process finds them by their working directory: every
//! session of a `pdo-*` socket of the user whose directory is under its root.
//! A socket no server listens on any more (its server killed) is removed on
//! the way.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use tracing::{info, warn};

/// The prefix of the sockets PDO's tmux servers listen on.
const SOCKET_PREFIX: &str = "pdo-";

/// How old a socket no server listens on is before it is removed: a server
/// that just bound its socket listens a moment later.
const DEAD_SOCKET_AGE: Duration = Duration::from_secs(2);

/// Remove `socket` when no server listens on it (a connection refused) and
/// it was bound at least `older_than` ago: whether it was removed.
///
/// A server bound anew at that path between the check and the removal
/// would lose its socket: the file must be the one checked (same inode),
/// which leaves only a window of a few microseconds, on a socket name drawn
/// at random.
fn remove_dead_socket(socket: &Path, older_than: Duration) -> bool {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    // A file that is no socket refuses a connection too: not ours to judge.
    let Some(checked) = std::fs::symlink_metadata(socket)
        .ok()
        .filter(|meta| meta.file_type().is_socket())
    else {
        return false;
    };
    let old = checked
        .modified()
        .ok()
        .and_then(|at| at.elapsed().ok())
        .is_some_and(|age| age >= older_than);
    let dead = matches!(
        std::os::unix::net::UnixStream::connect(socket),
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused
    );
    let same = std::fs::symlink_metadata(socket)
        .is_ok_and(|now| now.ino() == checked.ino() && now.dev() == checked.dev());
    old && dead && same && std::fs::remove_file(socket).is_ok()
}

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
    let dir = socket_dir(
        std::env::var_os("TMUX_TMPDIR").map(PathBuf::from),
        pdo_sandbox::adapters::host::host_uid(),
    );
    stop_inherited_sessions_in(&dir, root, &["TMUX"], DEAD_SOCKET_AGE)
}

/// [`stop_inherited_sessions`] over the sockets of `dir`, the variables
/// `dropped` left out of the environment of the tmux that lists the sessions
/// (`TMUX`, from which tmux guesses UTF-8: `-u` is then the only one at
/// play), a dead socket removed once `dead_after` old. Each tmux is pointed
/// at its socket's path (`-S`): `dir` alone says which sockets are looked at.
fn stop_inherited_sessions_in(
    dir: &Path,
    root: &Path,
    dropped: &[&str],
    dead_after: Duration,
) -> Option<u32> {
    let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Some(0);
    };
    let mut stopped = 0;
    let mut failed = false;
    for entry in entries.flatten() {
        let socket = entry.file_name().to_string_lossy().to_string();
        if !socket.starts_with(SOCKET_PREFIX) {
            continue;
        }
        let path = entry.path();
        // No server behind the socket: no tmux to run, only the file to
        // remove.
        if !may_have_server(&path) {
            if remove_dead_socket(&path, dead_after) {
                info!("removed the socket {socket}, no server listens on it");
            }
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
                "-S",
                &path.to_string_lossy(),
                "list-sessions",
                "-F",
                "#{session_name}\t#{session_path}",
            ])
            .output();
        let Ok(listed) = listed else { continue };
        if !listed.status.success() {
            // No server behind the socket: nothing left there but the file,
            // removed. Any other failure leaves its sessions unread: no proof.
            let error = String::from_utf8_lossy(&listed.stderr);
            if no_server(&error) {
                if remove_dead_socket(&path, dead_after) {
                    info!("removed the socket {socket}, no server listens on it");
                }
            } else {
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
                .arg("-S")
                .arg(&path)
                .args(["kill-session", "-t", &format!("={session}")])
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

/// Whether a server may listen on `socket`: a stale socket file refuses the
/// connection at once, without the cost of a `tmux` per socket (a machine
/// keeps thousands). Any other answer is left to tmux.
fn may_have_server(socket: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::io::ErrorKind;
        !matches!(
            std::os::unix::net::UnixStream::connect(socket),
            Err(e) if matches!(e.kind(), ErrorKind::ConnectionRefused | ErrorKind::NotFound)
        )
    }
    #[cfg(not(unix))]
    {
        let _ = socket;
        true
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

    #[cfg(unix)]
    #[test]
    fn a_stale_socket_has_no_server_a_live_one_may() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pdo-stale");
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        assert!(!may_have_server(&path), "a socket file nobody listens on");
        assert!(!may_have_server(&dir.path().join("pdo-none")));
        let live = dir.path().join("pdo-live");
        let _listener = std::os::unix::net::UnixListener::bind(&live).unwrap();
        assert!(may_have_server(&live));
    }

    #[test]
    fn only_a_socket_no_server_listens_on_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let (dead, live) = (dir.path().join("pdo-dead"), dir.path().join("pdo-live"));
        drop(std::os::unix::net::UnixListener::bind(&dead).unwrap());
        let _listening = std::os::unix::net::UnixListener::bind(&live).unwrap();
        let file = dir.path().join("pdo-file");
        std::fs::write(&file, "").unwrap();

        // Just bound: perhaps a server about to listen.
        assert!(!remove_dead_socket(&dead, Duration::from_secs(60)));
        assert!(dead.exists());
        assert!(remove_dead_socket(&dead, Duration::ZERO));
        assert!(!dead.exists());
        assert!(!remove_dead_socket(&live, Duration::ZERO));
        assert!(!remove_dead_socket(&file, Duration::ZERO));
        assert!(live.exists() && file.exists());
        assert!(!remove_dead_socket(&dead, Duration::ZERO), "gone already");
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
        // Sockets of its own: the machine's other tmux servers are not its to read.
        let sockets = tempfile::tempdir().unwrap();
        let socket = sockets.path().join("pdo-inherited-test");
        let start = |name: &str, dir: &Path| {
            Command::new("tmux")
                .arg("-S")
                .arg(&socket)
                .args(["new-session", "-d", "-s", name, "-c"])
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
            stop_inherited_sessions_in(
                sockets.path(),
                root.path(),
                &without_locale,
                DEAD_SOCKET_AGE
            ),
            Some(1)
        );
        let left = Command::new("tmux")
            .arg("-S")
            .arg(&socket)
            .args(["list-sessions", "-F", "#{session_name}"])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&left.stdout).trim(), "elsewhere");
        // Nothing left the second time.
        assert_eq!(
            stop_inherited_sessions_in(sockets.path(), root.path(), &["TMUX"], DEAD_SOCKET_AGE),
            Some(0)
        );
        let _ = Command::new("tmux")
            .arg("-S")
            .arg(&socket)
            .arg("kill-server")
            .status();
    }

    #[test]
    fn a_socket_whose_server_was_killed_is_removed_with_the_inherited_sessions() {
        if Command::new("tmux").arg("-V").output().is_err() {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        // Sockets of its own: the machine's other tmux servers are not its to read.
        let sockets = tempfile::tempdir().unwrap();
        let path = sockets.path().join("pdo-dead-test");
        // A server killed outright: its socket stays, no one listens on it.
        let started = Command::new("tmux")
            .arg("-S")
            .arg(&path)
            .args(["new-session", "-d", "-s", "s", "sleep 600"])
            .status()
            .unwrap();
        assert!(started.success());
        // The server and the agent of its pane, killed outright.
        let pids = Command::new("tmux")
            .arg("-S")
            .arg(&path)
            .args(["display-message", "-p", "#{pid} #{pane_pid}"])
            .output()
            .unwrap();
        let pids = String::from_utf8_lossy(&pids.stdout).to_string();
        let pids: Vec<&str> = pids.split_whitespace().collect();
        assert_eq!(pids.len(), 2, "{pids:?}");
        // The server first, so that it leaves its socket. Its death may take
        // its pane's process before `kill` reaches it (`kill` then fails):
        // both gone is what counts.
        let _ = Command::new("kill").arg("-KILL").args(&pids).status();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        // A zombie is gone too: nothing may reap it here.
        let alive = |pid: &&str| {
            std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
                stat.rsplit_once(')')
                    .is_some_and(|(_, rest)| !rest.trim_start().starts_with('Z'))
            })
        };
        while pids.iter().any(alive) {
            assert!(std::time::Instant::now() < deadline, "{pids:?} live on");
            std::thread::sleep(Duration::from_millis(20));
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::os::unix::net::UnixStream::connect(&path).is_ok() {
            assert!(std::time::Instant::now() < deadline, "the server lives on");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(path.exists(), "the socket is left");

        assert_eq!(
            stop_inherited_sessions_in(sockets.path(), root.path(), &["TMUX"], Duration::ZERO),
            Some(0)
        );
        assert!(!path.exists(), "the dead socket is removed");
    }
}
