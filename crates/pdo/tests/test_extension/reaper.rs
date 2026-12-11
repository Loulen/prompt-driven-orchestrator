//! What the tests' processes leave behind, found and stopped.
//!
//! - **Owned processes**: every Runner the test extension starts carries
//!   [`OWNER_ENV`], the process that started it as `<pid>:<start time>`
//!   ([`owner_tag`]). The tmux server it starts and that server's sessions
//!   inherit it. A test killed outright (`SIGKILL` by nextest on a timeout)
//!   runs no `Drop`: its Runners live on, their owner gone, and
//!   [`stop_orphans`] stops them at the next launch of a Runner fixture.
//! - **Processes under a folder**: [`processes_under`] lists those whose
//!   executable or working directory lies under a folder (a deleted one
//!   too), [`kill_under`] stops them: what a test checks, and what a guard
//!   stops before its temporary folder goes.
//!
//! Read from `/proc`: elsewhere, nothing is found and nothing is stopped.

use std::path::Path;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The variable naming the process that started a test's Runner.
pub const OWNER_ENV: &str = "PDO_TEST_RUNNER_OWNER";

/// This process as an owner: `<pid>:<start time>`, the start time telling a
/// reused pid apart; the pid alone where there is no `/proc`.
pub fn owner_tag() -> String {
    let pid = std::process::id();
    match start_time(pid) {
        Some(start) => format!("{pid}:{start}"),
        None => pid.to_string(),
    }
}

/// Whether the process an [`owner_tag`] names still runs. A tag without a
/// start time cannot be checked: alive.
pub fn owner_alive(tag: &str) -> bool {
    let Some((pid, start)) = tag.split_once(':') else {
        return true;
    };
    let Ok(pid) = pid.parse::<u32>() else {
        return true;
    };
    start_time(pid).is_some_and(|now| now == start)
}

/// The start time of `pid` (field 22 of `/proc/<pid>/stat`, in clock ticks
/// since boot); `None` when it does not run or there is no `/proc`.
fn start_time(pid: u32) -> Option<String> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The command name may hold spaces and parentheses: fields start after
    // the last `)`, at the state (field 3).
    let fields = &stat[stat.rfind(')')? + 1..];
    fields.split_whitespace().nth(19).map(str::to_string)
}

/// Every pid of `/proc`, this process' aside.
#[cfg(target_os = "linux")]
fn pids() -> Vec<u32> {
    let me = std::process::id();
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| *pid != me)
        .collect()
}

#[cfg(not(target_os = "linux"))]
fn pids() -> Vec<u32> {
    Vec::new()
}

/// The owner `pid` carries in its environment, if any.
fn owner_of(pid: u32) -> Option<String> {
    let environ = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    let prefix = format!("{OWNER_ENV}=");
    environ
        .split(|byte| *byte == 0)
        .filter_map(|var| std::str::from_utf8(var).ok())
        .find_map(|var| var.strip_prefix(&prefix).map(str::to_string))
}

/// The processes a test's Runner started whose owner no longer runs.
pub fn orphans() -> Vec<u32> {
    pids()
        .into_iter()
        .filter(|pid| owner_of(*pid).is_some_and(|owner| !owner_alive(&owner)))
        .collect()
}

/// Stop the processes of [`orphans`]: the Runners of a test killed
/// outright, their tmux servers and sessions. Returns once they are gone
/// (two seconds at most): a tmux server killed leaves its socket to remove.
pub fn stop_orphans() {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let left = orphans();
        if left.is_empty() || Instant::now() > deadline {
            return;
        }
        for pid in left {
            kill(pid);
        }
        // blocking: the setup or the teardown, before or after the daemon works
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The path a `/proc/<pid>/<link>` points at, its ` (deleted)` mark off.
#[cfg(target_os = "linux")]
fn link_of(pid: u32, link: &str) -> Option<PathBuf> {
    let target = std::fs::read_link(format!("/proc/{pid}/{link}")).ok()?;
    let text = target.to_string_lossy();
    Some(PathBuf::from(
        text.strip_suffix(" (deleted)").unwrap_or(&text).to_string(),
    ))
}

/// The live processes whose executable or working directory lies under
/// `dir` (gone or not), this one aside.
#[cfg(target_os = "linux")]
pub fn processes_under(dir: &Path) -> Vec<u32> {
    let mut roots = vec![dir.to_path_buf()];
    if let Ok(canonical) = dir.canonicalize() {
        roots.push(canonical);
    }
    pids()
        .into_iter()
        .filter(|pid| {
            ["exe", "cwd"].iter().any(|link| {
                link_of(*pid, link).is_some_and(|path| roots.iter().any(|r| path.starts_with(r)))
            })
        })
        .collect()
}

#[cfg(not(target_os = "linux"))]
pub fn processes_under(_dir: &Path) -> Vec<u32> {
    Vec::new()
}

/// `SIGKILL` to `pid`.
pub fn kill(pid: u32) {
    if let Ok(pid) = i32::try_from(pid) {
        // SAFETY: `kill` takes plain integers and touches no memory.
        unsafe { libc::kill(pid, libc::SIGKILL) };
    }
}

/// `SIGKILL` to every process of the group `pgid`.
pub fn kill_group(pgid: u32) {
    if let Ok(pgid) = i32::try_from(pgid) {
        // SAFETY: as in [`kill`]; a negative pid names the group.
        unsafe { libc::kill(-pgid, libc::SIGKILL) };
    }
}

/// Stop every process under `dir` ([`processes_under`]), again while one
/// shows up (a script relaunching a daemon), for at most two seconds.
pub fn kill_under(dir: &Path) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let left = processes_under(dir);
        if left.is_empty() || Instant::now() > deadline {
            return;
        }
        for pid in left {
            kill(pid);
        }
        // blocking: the setup or the teardown, before or after the daemon works
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The TCP ports `pid` listens on: its socket descriptors
/// (`/proc/<pid>/fd`) found listening in its network namespace's tables
/// (`/proc/<pid>/net/tcp`, `tcp6`). Empty where there is no `/proc`.
#[cfg(target_os = "linux")]
pub fn listening_ports(pid: u32) -> Vec<u16> {
    let inodes: Vec<String> = std::fs::read_dir(format!("/proc/{pid}/fd"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|fd| std::fs::read_link(fd.path()).ok())
        .filter_map(|target| {
            let target = target.to_string_lossy().into_owned();
            Some(
                target
                    .strip_prefix("socket:[")?
                    .strip_suffix(']')?
                    .to_string(),
            )
        })
        .collect();
    let mut ports: Vec<u16> = ["tcp", "tcp6"]
        .iter()
        .filter_map(|table| std::fs::read_to_string(format!("/proc/{pid}/net/{table}")).ok())
        .flat_map(|table| {
            table
                .lines()
                .skip(1)
                .filter_map(|line| {
                    // `sl local rem st tx:rx tr:when retrnsmt uid timeout inode`;
                    // `0A`: listening.
                    let fields: Vec<&str> = line.split_whitespace().collect();
                    let listens = fields.get(3) == Some(&"0A");
                    let ours = fields
                        .get(9)
                        .is_some_and(|inode| inodes.iter().any(|i| i == inode));
                    if !(listens && ours) {
                        return None;
                    }
                    let port = fields.get(1)?.rsplit_once(':')?.1;
                    u16::from_str_radix(port, 16).ok()
                })
                .collect::<Vec<_>>()
        })
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

#[cfg(not(target_os = "linux"))]
pub fn listening_ports(_pid: u32) -> Vec<u16> {
    Vec::new()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    /// The tag of a process that ran and is gone.
    fn gone_owner() -> String {
        let mut gone = Command::new("true").spawn().unwrap();
        let pid = gone.id();
        let start = start_time(pid).unwrap_or_else(|| "0".to_string());
        gone.wait().unwrap();
        format!("{pid}:{start}")
    }

    #[test]
    fn this_process_is_an_owner_alive_and_one_gone_is_not() {
        assert!(owner_alive(&owner_tag()));
        assert!(!owner_alive(&gone_owner()));
        // The same pid started again is another process.
        let me = std::process::id();
        assert!(!owner_alive(&format!("{me}:1")));
    }

    #[test]
    fn a_runner_whose_owner_is_gone_is_stopped_and_one_whose_owner_runs_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let spawn = |owner: &str| {
            Command::new("sleep")
                .arg("600")
                .current_dir(dir.path())
                .env(OWNER_ENV, owner)
                .process_group(0)
                .spawn()
                .unwrap()
        };
        let mut orphan = spawn(&gone_owner());
        let mut owned = spawn(&owner_tag());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !orphans().contains(&orphan.id()) {
            assert!(Instant::now() < deadline, "the orphan is never seen");
            // blocking: a sync #[test]
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!orphans().contains(&owned.id()));

        stop_orphans();
        assert!(orphan.wait().unwrap().code().is_none(), "killed");
        assert!(owned.try_wait().unwrap().is_none(), "its owner runs");
        assert_eq!(processes_under(dir.path()), vec![owned.id()]);

        kill_under(dir.path());
        assert!(owned.wait().unwrap().code().is_none(), "killed");
        assert!(processes_under(dir.path()).is_empty());
    }

    #[test]
    fn the_ports_a_process_listens_on_are_read() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(listening_ports(std::process::id()).contains(&port));
        drop(listener);
        assert!(!listening_ports(std::process::id()).contains(&port));
    }
}
