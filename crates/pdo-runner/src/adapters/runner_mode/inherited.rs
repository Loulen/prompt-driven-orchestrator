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
/// `list-sessions -F` prints them) whose working directory is under `root`.
pub(super) fn sessions_under(listed: &str, root: &Path) -> Vec<String> {
    listed
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(_, path)| Path::new(path).starts_with(root))
        .map(|(name, _)| name.to_string())
        .collect()
}

/// Stop every session a previous process left under `root` (on any `pdo-*`
/// socket: a relay port a killed process used may be this one's now): how
/// many were stopped, `None` when one could not be: no proof then.
pub(super) fn stop_inherited_sessions(root: &Path) -> Option<u32> {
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
        let listed = Command::new("tmux")
            .args([
                "-L",
                &socket,
                "list-sessions",
                "-F",
                "#{session_name}\t#{session_path}",
            ])
            .output();
        let Ok(listed) = listed else { continue };
        if !listed.status.success() {
            continue;
        }
        let listed = String::from_utf8_lossy(&listed.stdout);
        let mut sessions = sessions_under(&listed, root);
        sessions.extend(sessions_under(&listed, &canonical));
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
                      pdo-run-b-w-1\t/home/r/.pdo/runner-b/run-b\n\
                      garbage\n";
        assert_eq!(
            sessions_under(listed, Path::new("/home/r/.pdo/runner")),
            vec!["pdo-run-a-w-1".to_string()]
        );
    }

    #[test]
    fn a_session_left_on_another_socket_under_the_root_is_stopped_and_counted() {
        if Command::new("tmux").arg("-V").output().is_err() {
            return;
        }
        let root = tempfile::tempdir().unwrap();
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

        assert_eq!(stop_inherited_sessions(root.path()), Some(1));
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
