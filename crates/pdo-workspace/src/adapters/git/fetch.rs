//! Fetch every remote of a repository, read-only and non-interactive (#802,
//! ADR-0070 §1).

use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::time::{timeout_at, Instant};

use crate::application::FETCH_TIMEOUT;
use crate::domain::branches::{classify_fetch_error, FetchError, FetchErrorKind};

use super::branches::git_remote_names;
use super::repository::git_common_dir;

/// `FETCH_HEAD` as it stood before a fetch attempt, so a failed attempt can put it
/// back exactly as it was (#802).
///
/// git opens `FETCH_HEAD` for writing at the START of a fetch, so a fetch that reaches
/// no remote leaves it truncated and freshly dated — which would wipe out the "dernier
/// fetch réussi" the unknown state is supposed to report, and re-date it to the moment
/// of the failure. Restoring is not a mutation of the repo: it leaves it byte- and
/// mtime-identical to before PDO asked.
struct FetchHeadSnapshot {
    path: PathBuf,
    /// `None` when the file did not exist at all (a repo that never fetched).
    before: Option<(Vec<u8>, std::time::SystemTime)>,
}

impl FetchHeadSnapshot {
    fn take(repo: &Path) -> Option<Self> {
        let path = git_common_dir(repo)?.join("FETCH_HEAD");
        let before = std::fs::metadata(&path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|modified| Some((std::fs::read(&path).ok()?, modified)));
        Some(Self { path, before })
    }

    /// Put `FETCH_HEAD` back. Best-effort throughout: a repo we cannot write to is a
    /// reason to leave it alone, never a reason to fail a read-only fetch.
    fn restore(&self) {
        match &self.before {
            Some((bytes, modified)) => {
                if std::fs::write(&self.path, bytes).is_ok() {
                    if let Ok(file) = std::fs::OpenOptions::new().write(true).open(&self.path) {
                        let _ = file.set_modified(*modified);
                    }
                }
            }
            // Nothing was there before; the failed attempt's empty husk is the only
            // trace, and `last_fetch_at` already reads it as "never".
            None => {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }
}

/// A fetch in flight: its repo, and a digest of the environment it runs with
/// and of its bound, so two callers with different credentials, or with
/// different patience, never share one outcome (the digest keeps no value of
/// the environment in memory).
pub type FlightKey = (PathBuf, u64);

/// The outcome slot of a fetch in flight.
type Flight = tokio::sync::watch::Receiver<Option<Option<FetchError>>>;

/// The in-flight fetch of each repo, environment and bound, so concurrent callers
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
/// credentials) never run at once, since both write its refs and `FETCH_HEAD`.
fn repo_lock(repo: &Path) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    static LOCKS: std::sync::OnceLock<
        std::sync::Mutex<
            std::collections::HashMap<PathBuf, std::sync::Arc<tokio::sync::Mutex<()>>>,
        >,
    > = std::sync::OnceLock::new();
    LOCKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .entry(repo.to_path_buf())
        .or_default()
        .clone()
}

/// The flight `repo` fetched with `env`, `within` that long, joins.
fn flight_key(repo: &Path, env: &BTreeMap<String, String>, within: Duration) -> FlightKey {
    let mut hasher = DefaultHasher::new();
    env.hash(&mut hasher);
    within.hash(&mut hasher);
    (repo.to_path_buf(), hasher.finish())
}

/// [`fetch_all_remotes_within`] the bound of a fetch someone waits for in a
/// form, [`FETCH_TIMEOUT`].
pub async fn fetch_all_remotes(repo: &Path, env: &BTreeMap<String, String>) -> Option<FetchError> {
    fetch_all_remotes_within(repo, env, FETCH_TIMEOUT).await
}

/// Fetch every remote of `repo` with `env` added to git's environment (the
/// credentials an extension provides, never in an argv), pruning refs that
/// vanished server-side. Returns
/// `None` on success, or the named reason it did not happen (#802, ADR-0070 §1).
///
/// Read-only and **non-interactive by construction**: `GIT_TERMINAL_PROMPT=0` plus a
/// batch-mode ssh, so a missing credential fails with git's own message instead of
/// hanging on a prompt nobody can see (the precedent of `clone::clone_shallow`).
/// Never pushes, merges or rebases — that is the whole of ADR-0070 §2.
///
/// `within` bounds the whole call: the wait for another fetch of the repo, the
/// fetch, and what is learned of its remotes after it. A caller that wants a
/// shorter bound passes it here: dropping this future does not stop git.
///
/// Only ONE fetch per repo, environment and bound runs at a time: the form
/// fetches on open and on repo change, and the sync popover refetches, so three
/// overlapping asks on the same repo are routine. The second and third await the first's outcome. A
/// fetch of the same repo with another environment or bound waits for it, then
/// runs with what is left of its own bound.
///
/// A leader whose future is dropped mid-fetch (its HTTP client went away) releases
/// its flight on the way out, and its followers start over: one of them leads the
/// next fetch. Without that, every later fetch of the repo would join a dead flight.
/// The git it started runs on in a task of its own, to its end or its bound, and
/// keeps the repo's lock until then: killed with its caller, it would leave
/// `FETCH_HEAD` truncated, and the date of the last successful fetch lost.
pub async fn fetch_all_remotes_within(
    repo: &Path,
    env: &BTreeMap<String, String>,
    within: Duration,
) -> Option<FetchError> {
    enum Role {
        Leader(tokio::sync::watch::Sender<Option<Option<FetchError>>>),
        Follower(tokio::sync::watch::Receiver<Option<Option<FetchError>>>),
    }
    let bound = Bound {
        within,
        deadline: Instant::now() + within,
    };
    let key = flight_key(repo, env, within);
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
                            let (repo, env) = (repo.to_path_buf(), env.clone());
                            let fetch = tokio::spawn(async move {
                                let _one_at_a_time = one_at_a_time;
                                run_git_fetch(&repo, &env, bound).await
                            });
                            fetch.await.unwrap_or_else(|e| {
                                Some(FetchError {
                                    kind: FetchErrorKind::Failed,
                                    message: format!("git fetch failed: {e}"),
                                })
                            })
                        }
                        // Before git ran: nothing to put back.
                        Err(_) => Some(bound.exceeded()),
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

/// How long a call may take, and when that ends.
#[derive(Clone, Copy)]
struct Bound {
    within: Duration,
    deadline: Instant,
}

impl Bound {
    fn exceeded(&self) -> FetchError {
        FetchError {
            kind: FetchErrorKind::Timeout,
            message: format!("git fetch did not finish within {}s", self.within.as_secs()),
        }
    }
}

/// The fetch itself, with no in-flight bookkeeping. Split out so the join logic above
/// stays readable.
async fn run_git_fetch(
    repo: &Path,
    env: &BTreeMap<String, String>,
    bound: Bound,
) -> Option<FetchError> {
    match git_remote_names(repo) {
        // A repo with no remote is a legitimate case, not a failure to report as one:
        // named so the popover can say "no remote" instead of quoting git at the user.
        Ok(remotes) if remotes.is_empty() => {
            return Some(FetchError {
                kind: FetchErrorKind::NoRemote,
                message: "this repository has no remote".into(),
            });
        }
        Ok(_) => {}
        Err(e) => {
            return Some(FetchError {
                kind: FetchErrorKind::Failed,
                message: e,
            });
        }
    }

    // Taken BEFORE the attempt: git truncates FETCH_HEAD on its way in, so by the time
    // we know the fetch failed the previous date is already gone.
    let snapshot = FetchHeadSnapshot::take(repo);
    let failed = |error: FetchError| {
        if let Some(snapshot) = &snapshot {
            snapshot.restore();
        }
        Some(error)
    };

    // Non-interactive, the operator's own `GIT_SSH_COMMAND` kept with the batch
    // flag added: replacing it would break the very setups that need a custom
    // command, in the name of not prompting.
    let mut cmd = super::clone::network_git(&["fetch", "--all", "--prune", "--quiet"], env);
    cmd.current_dir(repo);

    let spawned = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => {
            return failed(FetchError {
                kind: FetchErrorKind::Failed,
                message: format!("cannot run git: {e}"),
            });
        }
    };

    match timeout_at(bound.deadline, spawned.wait_with_output()).await {
        Ok(Ok(output)) if output.status.success() => {
            learn_remote_heads(repo, env, bound.deadline).await;
            None
        }
        Ok(Ok(output)) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let message = if stderr.is_empty() {
                format!("git fetch exited with {}", output.status)
            } else {
                stderr.clone()
            };
            failed(FetchError {
                kind: classify_fetch_error(&stderr),
                message,
            })
        }
        Ok(Err(e)) => failed(FetchError {
            kind: FetchErrorKind::Failed,
            message: format!("git fetch failed: {e}"),
        }),
        Err(_) => failed(bound.exceeded()),
    }
}

/// After a successful fetch, ask each remote whose `<remote>/HEAD` is unset
/// which branch is its default (`git remote set-head --auto`): a remote added
/// with `git remote add` never learns it, and the default branche source
/// (ADR-0117) reads it. Best
/// effort, within what the fetch left of its bound: a failure leaves the fallback on
/// `main`/`master`.
async fn learn_remote_heads(repo: &Path, env: &BTreeMap<String, String>, deadline: Instant) {
    let Ok(remotes) = git_remote_names(repo) else {
        return;
    };
    for remote in remotes {
        if super::repository::ref_exists(repo, &format!("refs/remotes/{remote}/HEAD")) {
            continue;
        }
        let mut cmd = super::clone::network_git(&["remote", "set-head", &remote, "--auto"], env);
        cmd.current_dir(repo);
        if let Ok(child) = cmd.spawn() {
            let _ = timeout_at(deadline, child.wait_with_output()).await;
        }
    }
}
