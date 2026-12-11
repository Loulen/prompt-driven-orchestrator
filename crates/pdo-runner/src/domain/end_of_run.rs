//! The *Ménage de fin de Run* (ADR-0136): what a Runner stops of a Run the
//! daemon no longer entrusts to it as a live Run, decided from the list of
//! the Runs it still entrusts ([`EntrustedRun`]) and what the Runner holds.
//!
//! - a Run **ended** (terminal): its node sessions, and every process whose
//!   working directory is in its workspace, except its Pipeline Manager, its
//!   Run shell and what they launched; its workspace stays (`reopen_run`
//!   reuses it);
//! - a Run **gone** (archived, or entrusted no more): everything, then its
//!   workspace.
//!
//! Pure: the census of the processes and the signals are the adapters'.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pdo_session::domain::names::{parse_session_name, ParsedSession};
use serde::{Deserialize, Serialize};

/// How long a process has to end on `SIGTERM` before it is killed.
pub const TERM_GRACE: Duration = Duration::from_secs(10);

/// One Run the daemon entrusts to a Runner, and its state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntrustedRun {
    pub run_id: String,
    pub state: EntrustedState,
}

impl EntrustedRun {
    pub fn live(run_id: impl Into<String>) -> Self {
        Self {
            run_id: run_id.into(),
            state: EntrustedState::Live,
        }
    }

    pub fn ended(run_id: impl Into<String>) -> Self {
        Self {
            run_id: run_id.into(),
            state: EntrustedState::Ended,
        }
    }
}

/// The state of a Run the daemon entrusts to a Runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntrustedState {
    /// The Run lives: nothing of it is stopped.
    Live,
    /// The Run is terminal (completed, failed, skipped, halted): its
    /// Pipeline Manager stays reachable until it is archived.
    Ended,
}

/// What the Ménage de fin de Run does to one Run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunTidy {
    /// The Run ended: its node sessions and its processes stop, its Pipeline
    /// Manager, its Run shell and what they launched aside; its workspace
    /// stays.
    Ended,
    /// The Run is archived, or entrusted no more: everything stops, then its
    /// workspace goes.
    Gone,
}

/// The tidy of each Run a Runner holds (`held`: its workspaces on disk and
/// the Runs its process knows), against what the daemon entrusts it:
/// nothing for a live Run, [`RunTidy::Ended`] for a terminal one,
/// [`RunTidy::Gone`] for one absent from the list. `spared` keeps a Run out
/// of it: one whose launch reached the Runner after the list was written.
pub fn tidy_plan<'a>(
    held: impl IntoIterator<Item = &'a str>,
    entrusted: &[EntrustedRun],
    spared: impl Fn(&str) -> bool,
) -> Vec<(String, RunTidy)> {
    let states: HashMap<&str, EntrustedState> = entrusted
        .iter()
        .map(|run| (run.run_id.as_str(), run.state))
        .collect();
    let mut plan: BTreeMap<String, RunTidy> = BTreeMap::new();
    for run_id in held {
        if spared(run_id) {
            continue;
        }
        let tidy = match states.get(run_id) {
            Some(EntrustedState::Live) => continue,
            Some(EntrustedState::Ended) => RunTidy::Ended,
            None => RunTidy::Gone,
        };
        plan.insert(run_id.to_string(), tidy);
    }
    plan.into_iter().collect()
}

/// Whether `session` stays when its Run ended: its Pipeline Manager and its
/// Run shell, reachable until the Run is archived.
pub fn stays_until_archived(session: &str) -> bool {
    matches!(
        parse_session_name(session),
        Some(ParsedSession::Manager { .. } | ParsedSession::Shell { .. })
    )
}

/// The Run a session belongs to: a node's, a Pipeline Manager's, a Run
/// shell's.
fn run_of(session: &str) -> Option<String> {
    match parse_session_name(session)? {
        ParsedSession::NodeRun { run_id, .. }
        | ParsedSession::Manager { run_id }
        | ParsedSession::Shell { run_id } => Some(run_id),
        _ => None,
    }
}

/// The sessions of `run_id` among `sessions` that its tidy stops: every one
/// for a Run gone, all but those that stay until the archive for a Run ended.
pub fn sessions_to_stop<'a>(
    sessions: impl IntoIterator<Item = &'a str>,
    run_id: &str,
    tidy: RunTidy,
) -> Vec<String> {
    let mut stopped: Vec<String> = sessions
        .into_iter()
        .filter(|s| run_of(s).as_deref() == Some(run_id))
        .filter(|s| tidy == RunTidy::Gone || !stays_until_archived(s))
        .map(String::from)
        .collect();
    stopped.sort();
    stopped
}

/// One process, as the census reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessEntry {
    pub pid: u32,
    pub ppid: u32,
    /// Its name (`comm`), for the Runner's log.
    pub name: String,
    /// Its working directory; `None` when it cannot be read (another user's,
    /// a zombie).
    pub cwd: Option<PathBuf>,
}

/// The processes of `census` a tidy of `run_id` stops: those whose working
/// directory is under one of `dirs` but in no other Run's directory nested
/// there (a Run of a repository inside this Run's worktree), except
/// `spared_roots` and their descendants (the Pipeline Manager's panes, for a
/// Run ended) and `never` (the Runner itself, its ancestors and descendants,
/// its tmux server). `run_id` `None`: everything under `dirs`.
pub fn processes_to_stop<'a>(
    census: &'a [ProcessEntry],
    dirs: &[PathBuf],
    run_id: Option<&str>,
    spared_roots: &[u32],
    never: &[u32],
) -> Vec<&'a ProcessEntry> {
    let spared = descendants(census, spared_roots);
    census
        .iter()
        .filter(|p| !spared.contains(&p.pid) && !never.contains(&p.pid))
        .filter(|p| {
            p.cwd.as_deref().is_some_and(|cwd| {
                under_any(cwd, dirs) && !run_id.is_some_and(|id| in_another_run(cwd, dirs, id))
            })
        })
        .collect()
}

/// Whether `cwd`, under one of `dirs`, is in the directory of a Run other
/// than `run_id` nested there (`…/.pdo/runs/<other>/…`).
fn in_another_run(cwd: &Path, dirs: &[PathBuf], run_id: &str) -> bool {
    dirs.iter()
        .filter_map(|dir| cwd.strip_prefix(dir).ok())
        .any(|rest| {
            let parts: Vec<&std::ffi::OsStr> = rest.iter().collect();
            parts
                .windows(3)
                .any(|w| w[0] == ".pdo" && w[1] == "runs" && w[2] != run_id)
        })
}

/// Whether `path` is one of `dirs` or under one.
pub fn under_any(path: &Path, dirs: &[PathBuf]) -> bool {
    dirs.iter().any(|dir| path.starts_with(dir))
}

/// `roots` and every process that descends from one of them in `census`.
pub fn descendants(census: &[ProcessEntry], roots: &[u32]) -> HashSet<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for p in census {
        children.entry(p.ppid).or_default().push(p.pid);
    }
    let mut found: HashSet<u32> = HashSet::new();
    let mut todo: Vec<u32> = roots.to_vec();
    while let Some(pid) = todo.pop() {
        if !found.insert(pid) {
            continue;
        }
        if let Some(kids) = children.get(&pid) {
            todo.extend(kids.iter().copied());
        }
    }
    found
}

/// `pid` and its ancestors in `census`.
pub fn ancestors(census: &[ProcessEntry], pid: u32) -> Vec<u32> {
    let parents: HashMap<u32, u32> = census.iter().map(|p| (p.pid, p.ppid)).collect();
    let mut chain = vec![pid];
    let mut current = pid;
    while let Some(&parent) = parents.get(&current) {
        if parent == 0 || chain.contains(&parent) {
            break;
        }
        chain.push(parent);
        current = parent;
    }
    chain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, ppid: u32, cwd: Option<&str>) -> ProcessEntry {
        ProcessEntry {
            pid,
            ppid,
            name: format!("p{pid}"),
            cwd: cwd.map(PathBuf::from),
        }
    }

    #[test]
    fn a_live_run_is_left_an_ended_one_tidied_an_absent_one_gone() {
        let entrusted = [EntrustedRun::live("a"), EntrustedRun::ended("b")];
        let plan = tidy_plan(["c", "b", "a"], &entrusted, |_| false);
        assert_eq!(
            plan,
            vec![
                ("b".to_string(), RunTidy::Ended),
                ("c".to_string(), RunTidy::Gone)
            ]
        );
    }

    #[test]
    fn a_run_launched_after_the_list_is_spared() {
        let plan = tidy_plan(["new", "old"], &[], |run| run == "new");
        assert_eq!(plan, vec![("old".to_string(), RunTidy::Gone)]);
    }

    #[test]
    fn an_empty_list_tidies_everything_the_runner_holds() {
        let plan = tidy_plan(["a", "a"], &[], |_| false);
        assert_eq!(plan, vec![("a".to_string(), RunTidy::Gone)]);
    }

    #[test]
    fn an_entrusted_run_round_trips_as_json() {
        let run = EntrustedRun::ended("r1");
        let json = serde_json::to_value(&run).unwrap();
        assert_eq!(json, serde_json::json!({"run_id": "r1", "state": "ended"}));
        assert_eq!(serde_json::from_value::<EntrustedRun>(json).unwrap(), run);
    }

    #[test]
    fn a_run_ended_keeps_its_manager_and_shell_a_run_gone_keeps_nothing() {
        const R1: &str = "20261210-150250-aaaaaaa";
        let sessions = [
            "pdo-20261210-150250-aaaaaaa-w-iter-1",
            "pdo-mgr-20261210-150250-aaaaaaa",
            "pdo-shell-20261210-150250-aaaaaaa",
            "pdo-20261210-150250-bbbbbbb-w-iter-1",
            "pdo-mgr-20261210-150250-bbbbbbb",
        ];
        assert_eq!(
            sessions_to_stop(sessions, R1, RunTidy::Ended),
            vec!["pdo-20261210-150250-aaaaaaa-w-iter-1"]
        );
        assert_eq!(
            sessions_to_stop(sessions, R1, RunTidy::Gone),
            vec![
                "pdo-20261210-150250-aaaaaaa-w-iter-1",
                "pdo-mgr-20261210-150250-aaaaaaa",
                "pdo-shell-20261210-150250-aaaaaaa"
            ]
        );
    }

    #[test]
    fn the_processes_under_the_workspace_stop_but_the_managers_tree_and_the_runner() {
        let ws = "/root/r1";
        let census = [
            p(1, 0, Some("/")),
            p(10, 1, Some("/home")),          // the Runner
            p(11, 10, Some(ws)),              // a git of the Runner, in the clone
            p(20, 1, Some("/root/r1/wt")),    // a detached server of an agent
            p(21, 20, Some("/root/r1/wt/x")), // its child
            p(30, 1, Some(ws)),               // the Manager's pane
            p(31, 30, Some("/root/r1/wt")),   // what the Manager launched
            p(40, 1, Some("/root/r10")),      // another Run, a prefix of this one
            p(50, 1, None),                   // unreadable
        ];
        let never: Vec<u32> = ancestors(&census, 10)
            .into_iter()
            .chain(descendants(&census, &[10]))
            .collect();
        let stopped: Vec<u32> =
            processes_to_stop(&census, &[PathBuf::from(ws)], Some("r1"), &[30], &never)
                .iter()
                .map(|p| p.pid)
                .collect();
        assert_eq!(stopped, vec![20, 21]);
        // Nothing spared: the Manager's tree goes too.
        let stopped: Vec<u32> =
            processes_to_stop(&census, &[PathBuf::from(ws)], Some("r1"), &[], &never)
                .iter()
                .map(|p| p.pid)
                .collect();
        assert_eq!(stopped, vec![20, 21, 30, 31]);
    }

    #[test]
    fn a_run_nested_in_the_workspace_is_never_this_runs() {
        let ws = PathBuf::from("/root/r1");
        let census = [
            p(20, 1, Some("/root/r1/.pdo/runs/r1/worktree")),
            p(
                21,
                1,
                Some("/root/r1/.pdo/runs/r1/worktree/sub/.pdo/runs/child/worktree"),
            ),
            p(22, 1, Some("/root/r1/.pdo/runs/r1/worktree/.pdo/runs/r1/x")),
        ];
        let stopped = |run: Option<&str>| -> Vec<u32> {
            processes_to_stop(&census, std::slice::from_ref(&ws), run, &[], &[])
                .iter()
                .map(|p| p.pid)
                .collect()
        };
        assert_eq!(stopped(Some("r1")), vec![20, 22]);
        assert_eq!(stopped(None), vec![20, 21, 22], "a stopping Runner: all");
    }

    #[test]
    fn ancestors_stop_at_a_loop_or_the_root() {
        let census = [p(2, 3, None), p(3, 2, None), p(5, 0, None)];
        assert_eq!(ancestors(&census, 2), vec![2, 3]);
        assert_eq!(ancestors(&census, 5), vec![5]);
        assert_eq!(ancestors(&census, 9), vec![9]);
    }
}
