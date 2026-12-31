//! A fake git, source tree and filesystem for the use-case tests (stage 2).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use pdo_kernel::extension_host::{GitAddress, GitCredentials};

use crate::application::ports::*;
use crate::domain::branches::{BranchEntry, BranchKind, BranchList, FetchError};
use crate::domain::browse::BrowseRootError;
use crate::domain::clone::CloneFailure;
use crate::domain::fast_forward::{FastForwardDone, FastForwardRefusal, FastForwardRefused};
use crate::domain::project::StoredSetting;
use crate::domain::provisioning::{ProvisioningPlan, ScopedRules};
use crate::domain::remote_reads::Remote;
use crate::domain::scaffold::{ScaffoldFile, ScaffoldOutcome};

use super::ready;

/// A git with one repository, `/repo` (and its clone `/clones/repo`), holding a local `main` one commit
/// behind `origin/main` and an `up-to-date` branch level with its upstream.
#[derive(Default)]
pub struct FakeGit {
    fetch_error: Mutex<Option<FetchError>>,
    /// The remotes that fail, by name, whatever `fetch_error` says.
    failing: Mutex<HashMap<String, FetchError>>,
    fetched: Mutex<Vec<String>>,
    moved: Mutex<Vec<String>>,
    created: Mutex<Vec<PathBuf>>,
    cloned: Mutex<Vec<PathBuf>>,
    /// The repositories already there: a creation reuses them.
    existing: Mutex<Vec<PathBuf>>,
    /// The URLs checked by `reach`.
    reached: Mutex<Vec<String>>,
    /// The credentials of each network operation, in order.
    credentials: Mutex<Vec<GitCredentials>>,
    /// `url.<to>.insteadOf <from>` of the machine, as `(from, to)`.
    rewriting: Mutex<Vec<(String, String)>>,
    /// The remotes given to repositories, over [`Git::remote_url`]'s own.
    held: Mutex<Vec<(PathBuf, String)>>,
    /// The URLs of the submodules of every repository.
    submodules: Mutex<Vec<String>>,
    /// How long each fetch was given, in order.
    bounds: Mutex<Vec<std::time::Duration>>,
    /// The clones wait for their cancel instead of ending.
    hold: std::sync::atomic::AtomicBool,
}

impl FakeGit {
    pub fn fail_fetch(&self, error: FetchError) {
        *self.fetch_error.lock().unwrap() = Some(error);
    }
    pub fn fail_remote(&self, name: &str, error: FetchError) {
        self.failing.lock().unwrap().insert(name.into(), error);
    }
    /// The machine's git sends the addresses starting with `from` to `to`.
    pub fn rewrite(&self, from: &str, to: &str) {
        self.rewriting
            .lock()
            .unwrap()
            .push((from.into(), to.into()));
    }
    /// The repository `repo` is a clone of `url`.
    pub fn hold_remote(&self, repo: &str, url: &str) {
        self.held.lock().unwrap().push((repo.into(), url.into()));
    }
    pub fn with_submodule(&self, url: &str) {
        self.submodules.lock().unwrap().push(url.into());
    }
    pub fn fetched(&self) -> Vec<String> {
        self.fetched.lock().unwrap().clone()
    }
    /// How long each fetch was given, in order.
    pub fn bounds(&self) -> Vec<std::time::Duration> {
        self.bounds.lock().unwrap().clone()
    }
    pub fn moved(&self) -> Vec<String> {
        self.moved.lock().unwrap().clone()
    }
    pub fn created(&self) -> Vec<PathBuf> {
        self.created.lock().unwrap().clone()
    }
    pub fn cloned(&self) -> Vec<PathBuf> {
        self.cloned.lock().unwrap().clone()
    }
    /// `path` already is a repository: creating it reuses it.
    pub fn reuse(&self, path: &str) {
        self.existing.lock().unwrap().push(PathBuf::from(path));
    }
    pub fn reached(&self) -> Vec<String> {
        self.reached.lock().unwrap().clone()
    }
    /// The credentials each fetch, clone and check ran with, in order.
    pub fn credentials(&self) -> Vec<GitCredentials> {
        self.credentials.lock().unwrap().clone()
    }
    pub fn hold_clones(&self) {
        self.hold.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Git for FakeGit {
    fn validate_repository(&self, path: &str) -> Result<PathBuf, String> {
        if path.starts_with('/') {
            Ok(PathBuf::from(path))
        } else {
            Err(format!("repository must be an absolute path: {path}"))
        }
    }
    fn branches(&self, _repo: &Path) -> Result<BranchList, String> {
        Ok(BranchList {
            branches: vec![BranchEntry {
                name: "main".into(),
                kind: BranchKind::Local,
                upstream: Some("origin/main".into()),
                ahead: Some(0),
                behind: Some(1),
                last_commit_at: None,
                last_commit_subject: None,
                head: true,
            }],
            last_fetch_at: None,
            fetch_error: None,
            unread_remotes: Vec::new(),
            default_source: None,
        })
    }
    fn default_source(
        &self,
        _repo: &Path,
        fixed: Option<&str>,
    ) -> crate::domain::default_source::DefaultSource {
        use crate::domain::default_source::{DefaultSource, DefaultSourceKind};
        DefaultSource {
            name: fixed.map_or("origin/main".into(), |b| format!("origin/{b}")),
            kind: if fixed.is_some() {
                DefaultSourceKind::Fixed
            } else {
                DefaultSourceKind::Remote
            },
            local: Some("main".into()),
            ahead_of_local: Some(1),
            last_commit_at: None,
            last_commit_subject: None,
        }
    }
    fn fetch<'a>(
        &'a self,
        repo: &'a Path,
        remotes: &'a [RemoteFetch],
        within: std::time::Duration,
    ) -> BoxFuture<'a, Vec<Option<FetchError>>> {
        self.bounds.lock().unwrap().push(within);
        self.fetched
            .lock()
            .unwrap()
            .push(repo.display().to_string());
        let every = self.fetch_error.lock().unwrap().clone();
        let failing = self.failing.lock().unwrap();
        let outcomes = remotes
            .iter()
            .map(|remote| {
                let given = remote.credentials.clone();
                self.credentials.lock().unwrap().push(given);
                failing.get(&remote.name).cloned().or(every.clone())
            })
            .collect();
        ready(outcomes)
    }
    /// `origin` of [`Self::remote_url`]; `/two` also has `second`, on another
    /// host.
    fn remotes(&self, repo: &Path) -> Result<Vec<Remote>, String> {
        let remote = |name: &str, url: String| Remote {
            name: name.into(),
            address: Some(self.address_of(&url)),
            skipped: false,
        };
        if repo == Path::new("/two") {
            return Ok(vec![
                remote("origin", "https://example.com/acme/two.git".into()),
                remote("second", "https://forge-b/acme/two.git".into()),
            ]);
        }
        let origin = self.remote_url(repo).map(|url| remote("origin", url));
        Ok(origin.into_iter().collect())
    }
    fn submodules(&self, _repo: &Path) -> Vec<GitAddress> {
        self.submodules
            .lock()
            .unwrap()
            .iter()
            .map(|url| self.address_of(url))
            .collect()
    }
    /// As written once the credentials hold a variable: they undo every
    /// rewriting.
    fn reached(&self, repo: &Path, remote: &str, credentials: &GitCredentials) -> Option<String> {
        let remotes = self.remotes(repo).ok()?;
        let address = remotes.into_iter().find(|r| r.name == remote)?.address?;
        Some(if credentials.env.is_empty() {
            address.reached().to_string()
        } else {
            address.written
        })
    }
    fn address_of(&self, url: &str) -> GitAddress {
        let address = GitAddress::new(url);
        // The last one given wins.
        let rules = self.rewriting.lock().unwrap();
        match rules.iter().rev().find(|(from, _)| url.starts_with(from)) {
            Some((from, to)) => address.rewritten_to(url.replacen(from, to, 1)),
            None => address,
        }
    }
    fn is_local_branch(&self, _repo: &Path, branch: &str) -> bool {
        !branch.contains('/')
    }
    fn fast_forward(
        &self,
        _repo: &Path,
        branch: &str,
    ) -> Result<FastForwardDone, FastForwardRefused> {
        if branch == "up-to-date" {
            return Err(FastForwardRefused::listed(
                FastForwardRefusal::UpToDate,
                "level".into(),
            ));
        }
        self.moved.lock().unwrap().push(branch.to_string());
        Ok(FastForwardDone {
            branch: branch.to_string(),
            upstream: format!("origin/{branch}"),
            from: "a".into(),
            to: "b".into(),
            commits: 1,
            subject: None,
            moved_checkout: None,
        })
    }
    /// `/repo` is a clone of example.com/acme/repo, `/denied` of
    /// example.com/acme/denied (whose remote refuses every credential).
    fn remote_url(&self, repo: &Path) -> Option<String> {
        let held = self.held.lock().unwrap();
        if let Some((_, url)) = held.iter().rev().find(|(path, _)| path == repo) {
            return Some(url.clone());
        }
        if repo == Path::new("/denied") {
            return Some("https://example.com/acme/denied.git".into());
        }
        (repo == Path::new("/repo") || repo == Path::new("/clones/repo"))
            .then(|| "https://me:token@example.com/acme/repo.git".into())
    }
    fn create_repository(
        &self,
        parent: &str,
        name: &str,
        _files: &[ScaffoldFile],
    ) -> Result<ScaffoldOutcome, String> {
        if !parent.starts_with('/') {
            return Err(format!("parent must be an absolute path: {parent}"));
        }
        let path = Path::new(parent).join(name);
        if self.existing.lock().unwrap().contains(&path) {
            return Ok(ScaffoldOutcome {
                path,
                created: false,
            });
        }
        self.created.lock().unwrap().push(path.clone());
        Ok(ScaffoldOutcome {
            path,
            created: true,
        })
    }
    /// Clones at once, its progress at 100 %, unless held (then it waits for
    /// its cancel); a URL naming `denied` is refused its credentials.
    fn clone_repository<'a>(
        &'a self,
        url: &'a str,
        dest: &'a Path,
        credentials: &'a GitCredentials,
        on_progress: Box<dyn Fn(&str) + Send + Sync + 'a>,
        cancel: tokio::sync::oneshot::Receiver<()>,
    ) -> BoxFuture<'a, Result<(), CloneFailure>> {
        self.credentials.lock().unwrap().push(credentials.clone());
        Box::pin(async move {
            if self.hold.load(std::sync::atomic::Ordering::SeqCst) {
                let _ = cancel.await;
                return Err(CloneFailure::Cancelled);
            }
            if url.contains("denied") {
                return Err(CloneFailure::Failed(
                    "fatal: Authentication failed for the URL".into(),
                ));
            }
            on_progress("Receiving objects: 100% (3/3), 1.00 KiB | 1.00 KiB/s, done.");
            self.cloned.lock().unwrap().push(dest.to_path_buf());
            Ok(())
        })
    }
    /// Answers, unless the URL names `denied` (its credentials refused).
    fn reach<'a>(
        &'a self,
        url: &'a str,
        credentials: &'a GitCredentials,
    ) -> BoxFuture<'a, Result<(), CloneFailure>> {
        self.credentials.lock().unwrap().push(credentials.clone());
        self.reached.lock().unwrap().push(url.to_string());
        ready(if url.contains("denied") {
            Err(CloneFailure::Failed(
                "fatal: Authentication failed for the URL".into(),
            ))
        } else {
            Ok(())
        })
    }
}

/// The clones folder `/clones`, the home `/home/me`.
pub struct FixedClonesFolder;

impl ClonesFolder for FixedClonesFolder {
    fn folder(&self) -> BoxFuture<'_, Result<PathBuf, String>> {
        ready(Ok(PathBuf::from("/clones")))
    }
    fn home(&self) -> Option<PathBuf> {
        Some(PathBuf::from("/home/me"))
    }
}

/// Records the last plan asked for and answers an empty one.
#[derive(Default)]
pub struct RecordingSourceTree(Mutex<Option<(PathBuf, Vec<ScopedRules>, String)>>);

impl RecordingSourceTree {
    pub fn last(&self) -> (PathBuf, Vec<ScopedRules>, String) {
        self.0
            .lock()
            .unwrap()
            .clone()
            .expect("a plan was asked for")
    }
}

impl SourceTree for RecordingSourceTree {
    fn plan(
        &self,
        repository: &Path,
        scoped: &[ScopedRules],
        git_ref: &str,
    ) -> anyhow::Result<ProvisioningPlan> {
        *self.0.lock().unwrap() = Some((
            repository.to_path_buf(),
            scoped.to_vec(),
            git_ref.to_string(),
        ));
        Ok(ProvisioningPlan::default())
    }
}

/// A disk where every folder exists, but those a test declares missing, and
/// that lists nothing.
#[derive(Default)]
pub struct FakeFiles {
    missing: Mutex<Vec<String>>,
}

impl FakeFiles {
    pub fn missing(&self, path: &str) {
        self.missing.lock().unwrap().push(path.to_string());
    }
}

impl FileBrowser for FakeFiles {
    fn browse(&self, _: Option<&str>, _: bool, _: bool) -> Result<Listing, BrowseRootError> {
        Err(BrowseRootError::NoDefault)
    }
    fn is_folder(&self, path: &str) -> bool {
        !self.missing.lock().unwrap().iter().any(|p| p == path)
    }
}

/// The skill context's word, scripted: refuses with `refusal` when set, and
/// records each `(current, next)` it was asked about.
#[derive(Default)]
pub struct ScriptedSkills {
    pub refusal: Mutex<Option<String>>,
    pub asked: Mutex<Vec<(Option<String>, String)>>,
}

impl SkillSelections for ScriptedSkills {
    fn refusal<'a>(
        &'a self,
        current: Option<&'a StoredSetting>,
        next: &'a StoredSetting,
    ) -> BoxFuture<'a, StoreResult<Option<String>>> {
        self.asked.lock().unwrap().push((
            current.map(|s| s.as_str().to_string()),
            next.as_str().to_string(),
        ));
        ready(Ok(self.refusal.lock().unwrap().clone()))
    }
}
