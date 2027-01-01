//! The processes of a machine by their working directory (ADR-0136): the
//! census `/proc` gives, and how a Runner stops those of a Run — `SIGTERM`,
//! then `SIGKILL` to what still runs after [`TERM_GRACE`].
//!
//! A process is found by its working directory, never by `PDO_RUN_ID`: an
//! agent's test stack started under `env -i` loses the variable, never its
//! directory. Outside Linux (no `/proc`), the census is empty: nothing stops.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pdo_session::application::ports::Tmux;
use tracing::{info, warn};

use crate::domain::end_of_run::{
    ancestors, descendants, processes_to_stop, sessions_to_stop, under_any, ProcessEntry, RunTidy,
    TERM_GRACE,
};

/// Where the kernel shows the processes.
pub const PROC: &str = "/proc";

/// Every process `proc_root` shows (a `/proc`, or a fake one in a test):
/// its parent and name from `<pid>/stat`, its working directory from the
/// `<pid>/cwd` link. An entry that is not a pid, or whose `stat` cannot be
/// read (a process gone meanwhile), is skipped.
pub fn census(proc_root: &Path) -> Vec<ProcessEntry> {
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return Vec::new();
    };
    let mut census: Vec<ProcessEntry> = entries
        .flatten()
        .filter_map(|entry| {
            let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
            read_process(&entry.path(), pid)
        })
        .collect();
    census.sort_by_key(|p| p.pid);
    census
}

fn read_process(dir: &Path, pid: u32) -> Option<ProcessEntry> {
    let stat = std::fs::read_to_string(dir.join("stat")).ok()?;
    let (name, _, ppid) = parse_stat(&stat)?;
    Some(ProcessEntry {
        pid,
        ppid,
        name,
        cwd: std::fs::read_link(dir.join("cwd")).ok(),
    })
}

/// The name, the state and the parent of a process from its `stat` line:
/// `pid (name) state ppid …`, the name possibly holding spaces and
/// parentheses.
fn parse_stat(stat: &str) -> Option<(String, String, u32)> {
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let name = stat.get(open + 1..close)?.to_string();
    let mut rest = stat.get(close + 1..)?.split_whitespace();
    let state = rest.next()?.to_string();
    let ppid = rest.next()?.parse().ok()?;
    Some((name, state, ppid))
}

/// What a tidy stopped of a Run: the Runner's log says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stopped {
    pub sessions: Vec<String>,
    /// `pid (name)` of each process stopped.
    pub processes: Vec<String>,
    /// How many of them needed `SIGKILL`.
    pub killed: usize,
}

impl Stopped {
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty() && self.processes.is_empty()
    }
}

/// How a Runner (the embedded one, or `pdo runner`) stops what a Run left
/// on its machine.
pub struct Tidier<'a> {
    /// Its tmux: the sessions of the Run, the panes of its Pipeline Manager.
    pub tmux: &'a dyn Tmux,
    /// Where it reads the processes (`/proc`).
    pub proc_root: &'a Path,
    /// How long a process has after `SIGTERM`.
    pub grace: Duration,
}

impl<'a> Tidier<'a> {
    pub fn new(tmux: &'a dyn Tmux) -> Self {
        Self {
            tmux,
            proc_root: Path::new(PROC),
            grace: TERM_GRACE,
        }
    }

    /// Stop what `tidy` stops of `run_id`: its sessions (each through
    /// `stop_session`, which the caller untracks first), then the processes
    /// whose working directory is under `dirs`, its Pipeline Manager's and
    /// Run shell's trees aside for a Run ended. `signalled` is called once all
    /// that stops is chosen and asked to: what the Run launches from then on is
    /// out of this tidy, whatever time its processes take to end.
    pub fn tidy(
        &self,
        run_id: &str,
        dirs: &[PathBuf],
        tidy: RunTidy,
        stop_session: &dyn Fn(&str),
        signalled: impl FnOnce(),
    ) -> Stopped {
        let sessions = self.tmux.list_pdo_sessions();
        let mut stopped = Stopped {
            sessions: sessions_to_stop(sessions.iter().map(String::as_str), run_id, tidy),
            ..Default::default()
        };
        for session in &stopped.sessions {
            stop_session(session);
        }
        let spared: Vec<u32> = match tidy {
            RunTidy::Gone => Vec::new(),
            RunTidy::Ended => [
                pdo_session::domain::names::manager_session_name(run_id),
                pdo_session::domain::names::shell_session_name(run_id),
            ]
            .iter()
            .filter(|s| sessions.contains(*s))
            .flat_map(|s| self.tmux.pane_pids(s))
            .collect(),
        };
        let dirs = with_canonical(dirs);
        let targets = self.signal_processes(&dirs, Some(run_id), &spared);
        signalled();
        (stopped.processes, stopped.killed) = self.wait_processes(&dirs, &targets);
        stopped
    }

    /// Stop every process whose working directory is under `dirs` (in no
    /// other Run's directory nested there, for `run_id`), but `spared` and
    /// their descendants: `pid (name)` of each, and how many needed
    /// `SIGKILL`. Never the calling process, its ancestors, its descendants
    /// (a git it runs there), nor its tmux server.
    pub fn stop_processes(
        &self,
        dirs: &[PathBuf],
        run_id: Option<&str>,
        spared: &[u32],
    ) -> (Vec<String>, usize) {
        let dirs = with_canonical(dirs);
        let targets = self.signal_processes(&dirs, run_id, spared);
        self.wait_processes(&dirs, &targets)
    }

    /// Ask every process [`Self::stop_processes`] stops to end: which ones.
    fn signal_processes(
        &self,
        dirs: &[PathBuf],
        run_id: Option<&str>,
        spared: &[u32],
    ) -> Vec<ProcessEntry> {
        let census = census(self.proc_root);
        let me = std::process::id();
        let mut never = ancestors(&census, me);
        never.extend(descendants(&census, &[me]));
        never.extend(self.tmux.server_pid());
        let targets: Vec<ProcessEntry> = processes_to_stop(&census, dirs, run_id, spared, &never)
            .into_iter()
            .cloned()
            .collect();
        for target in &targets {
            signal(target.pid, Signal::Term);
        }
        targets
    }

    /// Give `targets` their time to end, then kill those that still run:
    /// `pid (name)` of each, and how many were killed.
    fn wait_processes(&self, dirs: &[PathBuf], targets: &[ProcessEntry]) -> (Vec<String>, usize) {
        let deadline = Instant::now() + self.grace;
        let mut running: Vec<&ProcessEntry> = targets.iter().collect();
        loop {
            running.retain(|p| self.still_runs(p, dirs));
            if running.is_empty() || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        for target in &running {
            signal(target.pid, Signal::Kill);
        }
        let stopped = targets
            .iter()
            .map(|p| format!("{} ({})", p.pid, p.name))
            .collect();
        (stopped, running.len())
    }

    /// Whether `process` still runs where it ran: a pid taken since by
    /// another process (its directory elsewhere) is never signalled.
    fn still_runs(&self, process: &ProcessEntry, dirs: &[PathBuf]) -> bool {
        let dir = self.proc_root.join(process.pid.to_string());
        let zombie = std::fs::read_to_string(dir.join("stat"))
            .ok()
            .and_then(|stat| parse_stat(&stat))
            .is_none_or(|(_, state, _)| state == "Z");
        !zombie && std::fs::read_link(dir.join("cwd")).is_ok_and(|cwd| under_any(&cwd, dirs))
    }
}

/// `dirs` and their canonical forms: `/proc` names a directory by its real
/// path.
fn with_canonical(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = dirs.to_vec();
    for dir in dirs {
        if let Ok(real) = dir.canonicalize() {
            if !all.contains(&real) {
                all.push(real);
            }
        }
    }
    all
}

/// The processes of a tmux session as `proc_root` shows them: its `panes`
/// and their descendants (the harness a pane's shell started).
pub fn session_tree(panes: &[u32], proc_root: &Path) -> Vec<u32> {
    if panes.is_empty() {
        return Vec::new();
    }
    let mut tree: Vec<u32> = descendants(&census(proc_root), panes).into_iter().collect();
    tree.sort_unstable();
    tree
}

/// Whether every one of `pids` has exited: gone from `proc_root`, or a
/// zombie (it wrote all it will write).
pub fn all_exited(proc_root: &Path, pids: &[u32]) -> bool {
    pids.iter().all(|pid| {
        std::fs::read_to_string(proc_root.join(pid.to_string()).join("stat"))
            .ok()
            .and_then(|stat| parse_stat(&stat))
            .is_none_or(|(_, state, _)| state == "Z")
    })
}

enum Signal {
    Term,
    Kill,
}

#[cfg(unix)]
fn signal(pid: u32, signal: Signal) {
    use rustix::process::{kill_process, Pid, Signal as S};
    let Some(target) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
        return;
    };
    let sig = match signal {
        Signal::Term => S::TERM,
        Signal::Kill => S::KILL,
    };
    if let Err(e) = kill_process(target, sig) {
        if e != rustix::io::Errno::SRCH {
            warn!("process {pid} could not be signalled: {e}");
        }
    }
}

#[cfg(not(unix))]
fn signal(_pid: u32, _signal: Signal) {}

/// Say in the log what a tidy stopped of `run_id`.
pub fn log_stopped(run_id: &str, tidy: RunTidy, stopped: &Stopped) {
    if stopped.is_empty() {
        return;
    }
    let what = match tidy {
        RunTidy::Ended => "ended",
        RunTidy::Gone => "gone",
    };
    info!(
        "run {run_id} ({what}): end-of-run tidy stopped {} session(s) [{}] and {} process(es) [{}], {} of them killed after {}s",
        stopped.sessions.len(),
        stopped.sessions.join(", "),
        stopped.processes.len(),
        stopped.processes.join(", "),
        stopped.killed,
        TERM_GRACE.as_secs()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake `/proc`: `<pid>/stat` and `<pid>/cwd`.
    fn fake(root: &Path, pid: u32, ppid: u32, name: &str, cwd: &Path) {
        let dir = root.join(pid.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("stat"), format!("{pid} ({name}) S {ppid} 1 1 0")).unwrap();
        std::os::unix::fs::symlink(cwd, dir.join("cwd")).unwrap();
    }

    #[test]
    fn the_census_reads_each_pid_its_parent_its_name_and_its_directory() {
        let proc = tempfile::tempdir().unwrap();
        let ws = tempfile::tempdir().unwrap();
        fake(proc.path(), 42, 1, "my (odd) server", ws.path());
        fake(proc.path(), 7, 0, "init", Path::new("/"));
        std::fs::create_dir_all(proc.path().join("self")).unwrap();
        std::fs::create_dir_all(proc.path().join("99")).unwrap(); // gone: no stat
        let census = census(proc.path());
        assert_eq!(
            census,
            vec![
                ProcessEntry {
                    pid: 7,
                    ppid: 0,
                    name: "init".into(),
                    cwd: Some("/".into())
                },
                ProcessEntry {
                    pid: 42,
                    ppid: 1,
                    name: "my (odd) server".into(),
                    cwd: Some(ws.path().to_path_buf())
                },
            ]
        );
        assert!(super::census(&proc.path().join("none")).is_empty());
    }

    #[test]
    fn a_session_tree_is_its_panes_and_their_descendants_until_they_exit() {
        let proc = tempfile::tempdir().unwrap();
        let ws = tempfile::tempdir().unwrap();
        fake(proc.path(), 10, 1, "bash", ws.path());
        fake(proc.path(), 11, 10, "pi", ws.path());
        fake(proc.path(), 12, 11, "node", ws.path());
        fake(proc.path(), 20, 1, "other", ws.path());
        assert_eq!(session_tree(&[10], proc.path()), vec![10, 11, 12]);
        assert!(session_tree(&[], proc.path()).is_empty(), "a session gone");

        assert!(!all_exited(proc.path(), &[10, 11, 12]));
        std::fs::remove_dir_all(proc.path().join("10")).unwrap();
        std::fs::remove_dir_all(proc.path().join("12")).unwrap();
        assert!(!all_exited(proc.path(), &[10, 11, 12]), "pi still runs");
        std::fs::write(proc.path().join("11/stat"), "11 (pi) Z 10 1 1 0").unwrap();
        assert!(all_exited(proc.path(), &[10, 11, 12]), "a zombie wrote all");
        assert!(all_exited(proc.path(), &[]));
    }

    #[test]
    fn the_stat_line_gives_the_name_and_the_parent() {
        assert_eq!(
            parse_stat("12 (a b) R 3 4 5"),
            Some(("a b".to_string(), "R".to_string(), 3))
        );
        assert_eq!(parse_stat("garbage"), None);
    }

    /// A process detached from this test (its parent exits at once, so it
    /// is no child of the test), started in `dir`: its pid.
    #[cfg(target_os = "linux")]
    fn detached(dir: &Path, script: &str) -> u32 {
        let out = std::process::Command::new("bash")
            .args([
                "-c",
                &format!("setsid bash -c '{script}' >/dev/null 2>&1 & echo $!"),
            ])
            .current_dir(dir)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
    }

    #[cfg(target_os = "linux")]
    fn alive(pid: u32) -> bool {
        std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
            stat.rsplit_once(')')
                .is_some_and(|(_, rest)| !rest.trim_start().starts_with('Z'))
        })
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_detached_process_under_the_workspace_stops_and_one_elsewhere_lives_on() {
        let ws = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let inside = detached(ws.path(), "exec sleep 600");
        let stubborn = detached(ws.path(), "trap \"\" TERM; while :; do sleep 0.1; done");
        let outside = detached(elsewhere.path(), "exec sleep 600");
        std::thread::sleep(Duration::from_millis(300));
        assert!(alive(inside) && alive(stubborn) && alive(outside));

        let tmux = crate::adapters::embedded::testing::FakeTmux::default();
        let tidier = Tidier {
            tmux: &tmux,
            proc_root: Path::new(PROC),
            grace: Duration::from_millis(800),
        };
        let (stopped, killed) = tidier.stop_processes(&[ws.path().to_path_buf()], None, &[]);

        assert!(
            stopped.iter().any(|p| p.starts_with(&format!("{inside} ")))
                && stopped
                    .iter()
                    .any(|p| p.starts_with(&format!("{stubborn} "))),
            "{stopped:?}"
        );
        assert!(killed >= 1, "the one that ignores TERM is killed");
        let deadline = Instant::now() + Duration::from_secs(5);
        while (alive(inside) || alive(stubborn)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!alive(inside) && !alive(stubborn));
        assert!(alive(outside), "a process elsewhere lives on");
        signal(outside, Signal::Kill);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_spared_tree_lives_on() {
        let ws = tempfile::tempdir().unwrap();
        let manager = detached(ws.path(), "sleep 600 & wait");
        std::thread::sleep(Duration::from_millis(300));
        let tmux = crate::adapters::embedded::testing::FakeTmux::default();
        let tidier = Tidier {
            tmux: &tmux,
            proc_root: Path::new(PROC),
            grace: Duration::from_millis(500),
        };
        let (stopped, _) = tidier.stop_processes(&[ws.path().to_path_buf()], None, &[manager]);
        assert!(stopped.is_empty(), "{stopped:?}");
        assert!(alive(manager));
        let (stopped, _) = tidier.stop_processes(&[ws.path().to_path_buf()], None, &[]);
        assert_eq!(stopped.len(), 2, "the manager and its child: {stopped:?}");
    }
}
