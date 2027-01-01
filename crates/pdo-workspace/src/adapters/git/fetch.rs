//! Fetch the remotes of a repository, each on its own, read-only and
//! non-interactive (#802, ADR-0070 §1).

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{timeout_at, Instant};

use crate::application::ports::RemoteFetch;
use crate::domain::branches::{classify_fetch_error, FetchError, FetchErrorKind};
use crate::domain::remote_reads::leading;

use super::fetch_head::{fetch_head_of, FetchAttempt};

/// A fetch in flight: its repo, and a digest of the remotes it reads with the
/// environment of each and its bound, so two callers with different credentials,
/// or with different patience, never share one outcome (the digest keeps no
/// value of an environment in memory).
pub type FlightKey = (PathBuf, u64);

/// What a fetch gave: for each remote asked, `None` once read, else why not.
type Outcomes = Vec<Option<FetchError>>;

/// The outcome slot of a fetch in flight.
type Flight = tokio::sync::watch::Receiver<Option<Outcomes>>;

/// The in-flight fetch of each repo, environments and bound, so concurrent callers
/// **join** the running one instead of starting a second (spec #801). The value
/// is the outcome slot the leader publishes into; followers clone the receiver
/// and await it.
pub fn fetch_in_flight() -> &'static std::sync::Mutex<std::collections::HashMap<FlightKey, Flight>>
{
    static FLIGHTS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<FlightKey, Flight>>,
    > = std::sync::OnceLock::new();
    FLIGHTS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// The lock of each repo's fetches: two flights of one repo (two Actors, two
/// credentials, two of its worktrees) never run at once, since both write its refs
/// and `FETCH_HEAD`, which names the repo here.
fn repo_lock(repo: &Path) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    static LOCKS: std::sync::OnceLock<
        std::sync::Mutex<
            std::collections::HashMap<PathBuf, std::sync::Arc<tokio::sync::Mutex<()>>>,
        >,
    > = std::sync::OnceLock::new();
    // Named before the map is locked: it asks git.
    let name = fetch_head_of(repo).unwrap_or_else(|| repo.to_path_buf());
    LOCKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .entry(name)
        .or_default()
        .clone()
}

/// The flight a fetch of `remotes` in `repo`, `within` that long, joins.
fn flight_key(repo: &Path, remotes: &[RemoteFetch], within: Duration) -> FlightKey {
    let mut hasher = DefaultHasher::new();
    within.hash(&mut hasher);
    for remote in remotes {
        remote.name.hash(&mut hasher);
        remote.credentials.env.hash(&mut hasher);
    }
    (repo.to_path_buf(), hasher.finish())
}

/// Fetch each of `remotes` in `repo` **on its own**, with the environment of
/// its credentials added to git's (never in an argv), pruning the refs that
/// vanished server-side. Answers in their order: `None` for a remote that was
/// read, else the named reason it was not (#802, ADR-0070 §1); one failing
/// never keeps another from being read.
///
/// Read-only and **non-interactive by construction**: `GIT_TERMINAL_PROMPT=0` plus a
/// batch-mode ssh, so a missing credential fails with git's own message instead of
/// hanging on a prompt nobody can see (the precedent of `clone::clone_shallow`).
/// The remotes are read side by side: a silent host costs no more beside others
/// than alone. Never pushes, merges or rebases — that is the whole of ADR-0070 §2.
///
/// `within` bounds the whole call: the wait for another fetch of the repo, the
/// reads, and what is learned of the remotes after them. A caller that wants a
/// shorter bound passes it here: dropping this future does not stop git.
///
/// Only ONE fetch per repo, environments and bound runs at a time: the form fetches
/// on open and on repo change, and the sync popover refetches, so three overlapping
/// asks on the same repo are routine. The second and third await the first's outcome.
/// A fetch of the same repo with other credentials or another bound waits for it,
/// then runs with what is left of its own bound.
///
/// A leader whose future is dropped mid-fetch (its HTTP client went away) releases
/// its flight on the way out, and its followers start over: one of them leads the
/// next fetch. Without that, every later fetch of the repo would join a dead flight.
/// The git it started runs on in a task of its own, to its end or its bound, and
/// keeps the repo's lock until then: killed with its caller, it would leave
/// `FETCH_HEAD` truncated, and the date of the last successful fetch lost.
pub async fn fetch_remotes(repo: &Path, remotes: &[RemoteFetch], within: Duration) -> Outcomes {
    enum Role {
        Leader(tokio::sync::watch::Sender<Option<Outcomes>>),
        Follower(Flight),
    }
    let bound = Bound::from_now(within);
    let key = flight_key(repo, remotes, within);
    loop {
        let role = {
            let mut map = fetch_in_flight().lock().unwrap_or_else(|p| p.into_inner());
            match map.get(&key) {
                Some(rx) => Role::Follower(rx.clone()),
                None => {
                    let (tx, rx) = tokio::sync::watch::channel(None);
                    map.insert(key.clone(), rx);
                    Role::Leader(tx)
                }
            }
        };

        let mut rx = match role {
            Role::Follower(rx) => rx,
            Role::Leader(tx) => {
                let flight = FlightRelease(&key);
                let outcome = {
                    let turn = timeout_at(bound.deadline, repo_lock(repo).lock_owned()).await;
                    match turn {
                        Ok(one_at_a_time) => {
                            let (repo, asked) = (repo.to_path_buf(), remotes.to_vec());
                            let reads = tokio::spawn(async move {
                                let _one_at_a_time = one_at_a_time;
                                read_remotes(&repo, &asked, bound).await
                            });
                            reads.await.unwrap_or_else(|e| {
                                vec![Some(failed(format!("git fetch failed: {e}"))); remotes.len()]
                            })
                        }
                        // Before git ran: nothing to put back.
                        Err(_) => vec![Some(bound.exceeded()); remotes.len()],
                    }
                };
                // Leave the map BEFORE publishing, so a caller arriving after the result
                // starts a fresh fetch rather than joining a finished one. Followers that
                // already cloned the receiver still read the value: a watch receiver keeps
                // the last value after the sender is dropped.
                drop(flight);
                let _ = tx.send(Some(outcome.clone()));
                return outcome;
            }
        };

        loop {
            if rx.borrow().is_some() {
                break;
            }
            if rx.changed().await.is_err() {
                break;
            }
        }
        let published = rx.borrow().clone();
        match published {
            Some(outcome) => return outcome,
            // The leader was dropped before publishing: its flight is gone, start over.
            None => continue,
        }
    }
}

/// Removes a leader's flight from the in-flight map when dropped, whether the
/// leader finished or its future was dropped mid-fetch. Only a leader removes
/// its own key, and it does so once, so this never removes another flight.
struct FlightRelease<'a>(&'a FlightKey);

impl Drop for FlightRelease<'_> {
    fn drop(&mut self) {
        fetch_in_flight()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(self.0);
    }
}

/// How many remotes are read at once: enough to go side by side, few enough
/// not to be taken for a flood by a host that serves them all.
const READ_AT_ONCE: usize = 8;

/// How long a call may take, and when that ends.
#[derive(Clone, Copy)]
struct Bound {
    within: Duration,
    deadline: Instant,
}

impl Bound {
    fn from_now(within: Duration) -> Self {
        Self {
            within,
            deadline: Instant::now() + within,
        }
    }

    fn exceeded(&self) -> FetchError {
        FetchError {
            kind: FetchErrorKind::Timeout,
            message: format!("git fetch did not finish within {}s", self.within.as_secs()),
        }
    }
}

/// The fetch itself, with no in-flight bookkeeping: whatever was not read
/// within `bound` is given up.
async fn read_remotes(repo: &Path, remotes: &[RemoteFetch], bound: Bound) -> Outcomes {
    // Whatever ends this function before `succeeded` puts `FETCH_HEAD` back.
    let attempt = FetchAttempt::begin(repo);
    // Several reads write one FETCH_HEAD, each adding its lines to it: what
    // `git fetch --all` does, emptied once first.
    let append = remotes.len() > 1;
    if append {
        empty_fetch_head(repo);
    }

    let slots = Arc::new(Semaphore::new(READ_AT_ONCE));
    // Aborted when dropped, and git with it.
    let mut reads = JoinSet::new();
    for (at, remote) in remotes.iter().cloned().enumerate() {
        let (repo, slots) = (repo.to_path_buf(), slots.clone());
        reads.spawn(async move {
            let read = async {
                let _slot = slots.acquire().await;
                fetch_one(&repo, &remote, append).await
            };
            let error = timeout_at(bound.deadline, read)
                .await
                .unwrap_or_else(|_| Err(bound.exceeded()))
                .err();
            if error.is_none() {
                let learn = learn_remote_head(&repo, &remote);
                let _ = timeout_at(bound.deadline, learn).await;
            }
            (at, error)
        });
    }
    let mut outcomes: Outcomes =
        vec![Some(failed("the fetch was interrupted".into())); remotes.len()];
    while let Some(read) = reads.join_next().await {
        if let Ok((at, error)) = read {
            outcomes[at] = error;
        }
    }

    // The date is the repository's: it stands as it was unless its leading
    // remote was read, or one of them when none leads.
    let fresh = match leading(remotes.iter().map(|r| r.name.as_str())) {
        Some(at) => outcomes[at].is_none(),
        None => outcomes.iter().any(Option::is_none),
    };
    if let (true, Some(attempt)) = (fresh, attempt) {
        attempt.succeeded();
    }
    outcomes
}

fn failed(message: String) -> FetchError {
    FetchError {
        kind: FetchErrorKind::Failed,
        message,
    }
}

/// `git fetch` of one remote; `append` when others are read beside it.
async fn fetch_one(repo: &Path, remote: &RemoteFetch, append: bool) -> Result<(), FetchError> {
    let mut args = vec!["fetch", "--prune", "--quiet"];
    if append {
        args.push("--append");
    }
    args.extend(["--", &remote.name]);
    let mut attempts = 0;
    loop {
        attempts += 1;
        // Non-interactive, the operator's own `GIT_SSH_COMMAND` kept with the batch
        // flag added: replacing it would break the very setups that need a custom
        // command, in the name of not prompting.
        let mut cmd = super::clone::network_git(&args, &remote.credentials.env);
        let output = cmd
            .current_dir(repo)
            .spawn()
            .map_err(|e| failed(format!("cannot run git: {e}")))?
            .wait_with_output()
            .await
            .map_err(|e| failed(format!("git fetch failed: {e}")))?;
        if output.status.success() {
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        // Two remotes sharing a history bring the same new tag: the second to
        // write it finds it there, and reads on when asked again.
        if append && attempts < 4 && is_ref_contention(&stderr) {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        }
        return Err(FetchError {
            kind: classify_fetch_error(&stderr),
            message: if stderr.is_empty() {
                format!("git fetch exited with {}", output.status)
            } else {
                stderr
            },
        });
    }
}

/// Whether git failed on a ref, or a lock, another git was writing.
fn is_ref_contention(stderr: &str) -> bool {
    stderr.contains("cannot lock ref")
        || stderr.contains(".lock': File exists")
        || stderr.contains("shallow file has changed")
}

/// Empty the `FETCH_HEAD` git appends to in `repo` (its own one in a linked
/// worktree), as a fetch of every remote does before it reads them.
fn empty_fetch_head(repo: &Path) {
    let output = std::process::Command::new("git")
        .args(["rev-parse", "--git-path", "FETCH_HEAD"])
        .current_dir(repo)
        .output();
    if let Ok(output) = output {
        let path = repo.join(String::from_utf8_lossy(&output.stdout).trim());
        if output.status.success() && path.is_file() {
            let _ = std::fs::write(path, b"");
        }
    }
}

/// After a successful fetch, ask a remote whose `<remote>/HEAD` is unset
/// which branch is its default (`git remote set-head --auto`): a remote added
/// with `git remote add` never learns it, and the default branche source
/// (ADR-0117) reads it. Best effort: a failure leaves the fallback on
/// `main`/`master`.
async fn learn_remote_head(repo: &Path, remote: &RemoteFetch) {
    let name = &remote.name;
    if super::repository::ref_exists(repo, &format!("refs/remotes/{name}/HEAD")) {
        return;
    }
    let mut cmd = super::clone::network_git(
        &["remote", "set-head", name, "--auto"],
        &remote.credentials.env,
    );
    if let Ok(child) = cmd.current_dir(repo).spawn() {
        let _ = child.wait_with_output().await;
    }
}
