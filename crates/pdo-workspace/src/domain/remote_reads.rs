//! What reading the remotes of a repository gave (ADR-0070 §1), each read on
//! its own with the credentials of its host, and what it means for a cut.
//!
//! A repository with one remote never holds a Run: its failure is said, and
//! the cut is made from the last known state. With several, the remote the
//! branch comes from must answer; any other one that did not is only named.

use pdo_kernel::extension_host::{GitAddress, GitCredentials, GitRefusal};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::branches::{FetchError, FetchErrorKind};
use super::remote::{remote_host, shown_remote};

/// A remote of a repository, as its configuration has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub name: String,
    /// `None` when git knows no URL for it.
    pub address: Option<GitAddress>,
    /// `remote.<name>.skipFetchAll`: left out of a fetch of every remote.
    pub skipped: bool,
}

impl Remote {
    /// The URL git reaches it at, with the settings of this machine.
    pub fn url(&self) -> Option<&str> {
        self.address.as_ref().map(GitAddress::reached)
    }
}

/// A remote that could not be read, as New Run and the Run name it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UnreadRemote {
    /// Its name in the repository (`upstream`).
    pub remote: String,
    /// Its address, without the credentials it may hold.
    pub url: String,
    /// The host it is on, with its port when the address gives one.
    pub host: String,
    /// Why, git's own words last.
    pub message: String,
}

/// One remote, read or not.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RemoteRead {
    name: String,
    url: String,
    error: Option<FetchError>,
    /// Whose credentials its host refused, when that is the error.
    refusal: Option<GitRefusal>,
}

impl RemoteRead {
    /// How a sentence names it: its name, then its address.
    fn described(&self) -> String {
        described(&self.name, &self.url)
    }
}

fn described(name: &str, url: &str) -> String {
    format!("the remote `{name}` ({url})")
}

/// The remotes of a repository, each read or not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteReads {
    /// Why nothing could be read at all: no remote, a repository git cannot
    /// list the remotes of.
    nothing: Option<FetchError>,
    reads: Vec<RemoteRead>,
}

/// What the reads leave a Run to say, once nothing stops its cut.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CutReads {
    /// The Run is cut from the last known state, for this reason.
    pub error: Option<FetchError>,
    /// The remotes its branch does not come from, that were not read.
    pub unread: Vec<UnreadRemote>,
}

/// The remote a cut needs did not answer: no Run is cut from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeededRemoteUnread {
    pub kind: FetchErrorKind,
    /// Which remote on which host, and why.
    pub reason: String,
    pub remedy: String,
}

/// Whether a cut may be made after the reads.
pub type CutOutcome = Result<CutReads, NeededRemoteUnread>;

/// The place, among `names`, of the remote that speaks for the repository:
/// `origin`, else the only one; `None` when several share it.
pub fn leading<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<usize> {
    let names: Vec<&str> = names.into_iter().collect();
    names
        .iter()
        .position(|name| *name == "origin")
        .or((names.len() == 1).then_some(0))
}

/// The remote among `names` that the tracking ref `branch` (`origin/main`)
/// belongs to: the longest name, since one may hold a `/`.
pub fn remote_of<'a>(branch: &str, names: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    names
        .into_iter()
        .filter(|name| {
            branch
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|name| name.len())
}

impl RemoteReads {
    /// Nothing could be read, for `why`.
    pub fn nothing(why: FetchError) -> Self {
        Self {
            nothing: Some(why),
            reads: Vec::new(),
        }
    }

    /// `remote` was read with `credentials`, or was not for `error`: a
    /// refusal then names whose credentials its host refused.
    pub fn push(
        &mut self,
        remote: &Remote,
        credentials: &GitCredentials,
        error: Option<FetchError>,
    ) {
        let url = remote.url().unwrap_or(&remote.name);
        let shown = shown_remote(url);
        let refusal = error
            .as_ref()
            .filter(|e| e.kind == FetchErrorKind::Auth)
            .map(|_| {
                let doing = format!("reading {}", described(&remote.name, &shown));
                credentials.refused_run(&remote_host(url), &doing)
            });
        self.reads.push(RemoteRead {
            name: remote.name.clone(),
            error: error.map(|e| match remote.url() {
                Some(url) => e.naming_credentials(url, credentials),
                None => e,
            }),
            url: shown,
            refusal,
        });
    }

    /// Whether the repository has several remotes: each then speaks for its
    /// own branches only.
    fn several(&self) -> bool {
        self.reads.len() > 1
    }

    /// The failure that dates the repository as a whole: nothing to read, its
    /// leading remote, or every one of them.
    pub fn error(&self) -> Option<FetchError> {
        if let Some(why) = &self.nothing {
            return Some(why.clone());
        }
        match leading(self.reads.iter().map(|r| r.name.as_str())) {
            Some(at) => self.reads[at].error.clone(),
            None if self.reads.iter().all(|r| r.error.is_some()) => {
                self.reads.first().and_then(|r| r.error.clone())
            }
            None => None,
        }
    }

    /// The first failure among all the remotes, for what may be on any of
    /// them; `None` when every one was read.
    pub fn first_failure(&self) -> Option<FetchError> {
        let failed = || self.reads.iter().find_map(|read| read.error.clone());
        self.nothing.clone().or_else(failed)
    }

    /// The remotes that were not read, when the repository has several.
    pub fn unread(&self) -> Vec<UnreadRemote> {
        if !self.several() {
            return Vec::new();
        }
        self.reads
            .iter()
            .filter_map(|read| {
                Some(UnreadRemote {
                    remote: read.name.clone(),
                    url: read.url.clone(),
                    host: remote_host(&read.url),
                    message: read.error.as_ref()?.message.clone(),
                })
            })
            .collect()
    }

    /// Whether a Run may be cut from the tracking ref `branch`; `None` for a
    /// cut that needs no remote (a local branch, the local HEAD).
    pub fn before_cut(&self, branch: Option<&str>) -> CutOutcome {
        if !self.several() {
            return Ok(CutReads {
                error: self.error(),
                unread: Vec::new(),
            });
        }
        let names = self.reads.iter().map(|r| r.name.as_str());
        let needed = branch.and_then(|branch| remote_of(branch, names));
        let failed = self
            .reads
            .iter()
            .find(|read| Some(read.name.as_str()) == needed)
            .and_then(|read| Some((read, read.error.as_ref()?)));
        match failed {
            Some((read, error)) => Err(NeededRemoteUnread::new(read, error)),
            None => Ok(CutReads {
                error: None,
                unread: self.unread(),
            }),
        }
    }
}

impl NeededRemoteUnread {
    fn new(read: &RemoteRead, error: &FetchError) -> Self {
        let (reason, remedy) = match &read.refusal {
            Some(refusal) => (refusal.reason.clone(), refusal.remedy.clone()),
            None => (
                format!(
                    "{} could not be read: {}",
                    read.described(),
                    error.message.trim()
                ),
                format!(
                    "Check that {} answers, then try again.",
                    remote_host(&read.url)
                ),
            ),
        };
        Self {
            kind: error.kind,
            reason,
            remedy,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote(name: &str, url: &str) -> Remote {
        Remote {
            name: name.into(),
            address: Some(GitAddress::new(url)),
            skipped: false,
        }
    }

    fn error(kind: FetchErrorKind, message: &str) -> FetchError {
        FetchError {
            kind,
            message: message.into(),
        }
    }

    /// `origin` on forge-a and `second` on forge-b, with their errors.
    fn two(origin: Option<FetchError>, second: Option<FetchError>) -> RemoteReads {
        let mut reads = RemoteReads::default();
        let daemon = GitCredentials::daemon();
        reads.push(
            &remote("origin", "https://forge-a/acme/app.git"),
            &daemon,
            origin,
        );
        reads.push(
            &remote("second", "https://me:tok@forge-b:8443/acme/app.git"),
            &daemon,
            second,
        );
        reads
    }

    fn refused() -> FetchError {
        error(FetchErrorKind::Auth, "fatal: Authentication failed")
    }

    #[test]
    fn a_remote_the_cut_does_not_need_is_only_named() {
        let reads = two(None, Some(refused()));
        assert_eq!(
            reads.error(),
            None,
            "origin was read: the numbers are fresh"
        );
        let cut = reads.before_cut(Some("origin/main")).unwrap();
        assert_eq!(cut.error, None);
        assert_eq!(
            cut.unread,
            vec![UnreadRemote {
                remote: "second".into(),
                url: "https://forge-b:8443/acme/app.git".into(),
                host: "forge-b:8443".into(),
                message: "The daemon's git credentials were refused for forge-b:8443: \
                          fatal: Authentication failed"
                    .into(),
            }]
        );
        // Neither does a local branch, nor the local HEAD, need a remote.
        assert_eq!(reads.before_cut(None).unwrap(), cut);
    }

    #[test]
    fn the_remote_the_cut_needs_refuses_it_by_its_name_address_and_host() {
        let reads = two(None, Some(refused()));
        let refusal = reads.before_cut(Some("second/feature")).unwrap_err();
        assert_eq!(
            refusal.reason,
            "the daemon's git credentials were refused for forge-b:8443 while reading \
             the remote `second` (https://forge-b:8443/acme/app.git)"
        );
        assert!(refusal.remedy.contains("forge-b:8443"));

        let silent = two(
            Some(error(
                FetchErrorKind::Timeout,
                "git fetch did not finish within 20s",
            )),
            None,
        );
        assert!(silent.before_cut(Some("second/feature")).is_ok());
        let refusal = silent.before_cut(Some("origin/main")).unwrap_err();
        assert_eq!(refusal.kind, FetchErrorKind::Timeout);
        assert_eq!(
            refusal.reason,
            "the remote `origin` (https://forge-a/acme/app.git) could not be read: \
             git fetch did not finish within 20s"
        );
        assert_eq!(
            refusal.remedy,
            "Check that forge-a answers, then try again."
        );
    }

    #[test]
    fn a_single_remote_never_refuses_a_cut() {
        let mut reads = RemoteReads::default();
        let offline = error(FetchErrorKind::Network, "offline");
        reads.push(
            &remote("origin", "https://forge-a/a.git"),
            &GitCredentials::daemon(),
            Some(offline.clone()),
        );
        let cut = reads.before_cut(Some("origin/main")).unwrap();
        assert_eq!(cut.error, Some(offline));
        assert!(cut.unread.is_empty() && reads.unread().is_empty());
    }

    #[test]
    fn a_repository_without_remote_says_so() {
        let why = error(FetchErrorKind::NoRemote, "this repository has no remote");
        let reads = RemoteReads::nothing(why.clone());
        assert_eq!(reads.error(), Some(why.clone()));
        assert_eq!(reads.before_cut(None).unwrap().error, Some(why));
    }

    #[test]
    fn without_an_origin_the_repository_failed_when_every_remote_did() {
        let build = |second: Option<FetchError>| {
            let mut reads = RemoteReads::default();
            let daemon = GitCredentials::daemon();
            reads.push(&remote("a", "https://a/x"), &daemon, Some(refused()));
            reads.push(&remote("b", "https://b/x"), &daemon, second);
            reads
        };
        assert_eq!(build(None).error(), None);
        let all = build(Some(refused())).error().unwrap();
        assert!(all.message.contains("refused for a:"), "{}", all.message);
    }

    #[test]
    fn a_tracking_ref_belongs_to_the_longest_remote_name() {
        let names = ["origin", "origin/nested"];
        assert_eq!(remote_of("origin/nested/x", names), Some("origin/nested"));
        assert_eq!(remote_of("origin/x", names), Some("origin"));
        assert_eq!(remote_of("originx/y", names), None);
        assert_eq!(remote_of("main", names), None);
    }
}
