//! Fetch the remotes of a repository, each with the credentials of its own
//! host, then answer its refreshed branch list (#802) or whether a Run may be
//! cut from it. The ONE place the daemon talks to a remote, and only on a human
//! intention (form opened, repo changed, sync clicked, Run created, a Run
//! archived whose work reads as not merged).

use std::path::Path;
use std::time::Duration;

use pdo_kernel::extension_host::{
    ExtensionHost, GitAddress, GitCredentials, GitOperation, GitOperationKind,
};
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};

use crate::domain::branches::{BranchList, FetchError, FetchErrorKind};
use crate::domain::default_source::DefaultSource;
use crate::domain::remote_reads::{remote_of, CutOutcome, Remote, RemoteReads};

use super::error::{WorkspaceError, WorkspaceResult};
use super::ports::{Git, RemoteFetch};
use super::workspace::Workspace;

/// How long a fetch may take before it is abandoned (spec #801: "de l'ordre de vingt
/// secondes"). The form fetches on open, so an unreachable remote must not keep a
/// spinner alive for git's own (unbounded) patience.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(20);

/// Fetch each remote of `repo` (`kind`: a gesture's fetch, a Trigger's) for
/// `actor` in `project`, side by side: each with the credentials the
/// extensions provide for **its** URL, else the daemon's, all of them `within`
/// that long. One that fails never keeps another from being read; a refusal
/// names whose credentials its host refused.
pub async fn fetch_for(
    git: &dyn Git,
    host: &dyn ExtensionHost,
    repo: &Path,
    actor: &Actor,
    kind: GitOperationKind,
    project: Option<&str>,
    within: Duration,
) -> RemoteReads {
    let remotes = match git.remotes(repo) {
        // A repo with no remote is a legitimate case, not a failure to report as one:
        // named so the popover can say "no remote" instead of quoting git at the user.
        Ok(remotes) if remotes.is_empty() => {
            return RemoteReads::nothing(FetchError {
                kind: FetchErrorKind::NoRemote,
                message: "this repository has no remote".into(),
            });
        }
        Ok(remotes) => remotes
            .into_iter()
            .filter(|r| !r.skipped)
            .collect::<Vec<_>>(),
        Err(message) => {
            return RemoteReads::nothing(FetchError {
                kind: FetchErrorKind::Failed,
                message,
            });
        }
    };
    // Every address the gesture reaches; without an extension, nobody asks.
    let mut reached: Vec<GitAddress> = remotes.iter().filter_map(|r| r.address.clone()).collect();
    if !host.allows_everything() {
        reached.extend(git.submodules(repo));
    }
    let credentials_for = |address: &GitAddress| {
        let mut operation = GitOperation::new(actor.clone(), address.reached(), kind)
            .at(address.clone())
            .beside(others(&reached, address));
        if let Some(project) = project {
            operation = operation.in_project(project);
        }
        host.git_credentials(&operation)
    };
    let (remotes, fetches): (Vec<Remote>, Vec<RemoteFetch>) = remotes
        .into_iter()
        .map(|remote| {
            let credentials = match &remote.address {
                Some(address) => credentials_for(address),
                None => GitCredentials::daemon(),
            };
            let name = remote.name.clone();
            (remote, RemoteFetch { name, credentials })
        })
        .unzip();
    let outcomes = git.fetch(repo, &fetches, within).await;
    let mut reads = RemoteReads::default();
    for ((mut remote, fetch), error) in remotes.into_iter().zip(&fetches).zip(outcomes) {
        // What the extension gave may have undone a rewriting: a failure
        // names the host git went to.
        if let (Some(_), Some(address)) = (&error, &mut remote.address) {
            if address.effective.is_some() && !fetch.credentials.env.is_empty() {
                if let Some(url) = git.reached(repo, &remote.name, &fetch.credentials) {
                    *address = GitAddress::new(&address.written).rewritten_to(url);
                }
            }
        }
        reads.push(&remote, &fetch.credentials, error);
    }
    reads
}

/// The addresses among `reached` that are not `address`, each once.
fn others(reached: &[GitAddress], address: &GitAddress) -> Vec<GitAddress> {
    let mut others: Vec<GitAddress> = Vec::new();
    for other in reached {
        if other.written != address.written && !others.contains(other) {
            others.push(other.clone());
        }
    }
    others
}

/// Whether a Run may be cut from `branch` of `repo` after `reads`: a local
/// branch, or the local HEAD (`None`), needs no remote.
pub fn cut_after(
    git: &dyn Git,
    repo: &Path,
    branch: Option<&str>,
    reads: &RemoteReads,
) -> CutOutcome {
    reads.before_cut(branch.filter(|branch| !git.is_local_branch(repo, branch)))
}

impl Workspace {
    /// A failed fetch is **not** an error: the list is still the truth on disk,
    /// and it comes back with `fetch_error` set (ADR-0070 §1). The only refusals
    /// are a path that is not a repository and a list git cannot read.
    ///
    /// The fetch runs with the credentials the extensions provide for `actor`
    /// (in the repository's Projet when it is in one only), else the daemon's;
    /// a refusal names which.
    pub async fn fetch_remotes(&self, actor: &Actor, path: &str) -> WorkspaceResult<BranchList> {
        let repo = self
            .git
            .validate_repository(path)
            .map_err(WorkspaceError::Invalid)?;
        let path = repo.display().to_string();
        let projects = self.projects_of_repository(&path).await;
        let project = match projects.as_slice() {
            [only] => Some(only.clone()),
            _ => None,
        };
        self.authorize(
            actor,
            Operation::new(ResourceKind::Repository, Verb::Action("fetch".into()))
                .on(path)
                .in_projects(projects),
        )?;
        let reads = fetch_for(
            &*self.git,
            self.host(),
            &repo,
            actor,
            GitOperationKind::Fetch,
            project.as_deref(),
            FETCH_TIMEOUT,
        )
        .await;
        let mut list = self.git.branches(&repo).map_err(WorkspaceError::Git)?;
        list.fetch_error = reads.error();
        list.unread_remotes = reads.unread();
        Ok(list)
    }

    /// The default branche source of the repository at `path` (`fixed` being
    /// the branch it fixes in the Projet), read **after a fetch** for `actor`
    /// in `project`, and whether a Run may be cut from it (ADR-0117). `None`
    /// when `path` is not a repository. No authorization here: the Run's
    /// creation that asks is the gesture, already authorized.
    pub async fn default_source_after_fetch(
        &self,
        actor: &Actor,
        path: &str,
        fixed: Option<&str>,
        project: Option<&str>,
    ) -> Option<(DefaultSource, CutOutcome)> {
        let repo = self.git.validate_repository(path).ok()?;
        let reads = fetch_for(
            &*self.git,
            self.host(),
            &repo,
            actor,
            GitOperationKind::Fetch,
            project,
            FETCH_TIMEOUT,
        )
        .await;
        let source = self.git.default_source(&repo, fixed);
        let cut = cut_after(&*self.git, &repo, Some(&source.name), &reads);
        Some((source, cut))
    }

    /// Whether a Run may be cut from `branch`, which the gesture of `actor` in
    /// `project` names in the repository at `path`. Read for a tracking ref of
    /// a repository with several remotes only: its remote may be on a host
    /// that refuses `actor`. `None` otherwise: the branch is cut as it is,
    /// without a fetch (ADR-0070 §3). No authorization here, as above.
    pub async fn named_source_after_fetch(
        &self,
        actor: &Actor,
        path: &str,
        branch: &str,
        project: Option<&str>,
    ) -> Option<CutOutcome> {
        let repo = self.git.validate_repository(path).ok()?;
        if self.git.is_local_branch(&repo, branch) {
            return None;
        }
        let mut remotes = self.git.remotes(&repo).ok()?;
        remotes.retain(|remote| !remote.skipped);
        remote_of(branch, remotes.iter().map(|r| r.name.as_str())).filter(|_| remotes.len() > 1)?;
        let reads = fetch_for(
            &*self.git,
            self.host(),
            &repo,
            actor,
            GitOperationKind::Fetch,
            project,
            FETCH_TIMEOUT,
        )
        .await;
        Some(cut_after(&*self.git, &repo, Some(branch), &reads))
    }

    /// Refresh the remote-tracking refs of the repository at `path` for
    /// `actor` in `project`, `within` that long; `None` once every remote was
    /// read, else why the refs of one are as old as its last fetch. No authorization here: the archive
    /// that asks is the gesture, already authorized.
    pub async fn refresh_remotes(
        &self,
        actor: &Actor,
        path: &str,
        project: Option<&str>,
        within: Duration,
    ) -> Option<FetchError> {
        let repo = match self.git.validate_repository(path) {
            Ok(repo) => repo,
            Err(message) => {
                return Some(FetchError {
                    kind: FetchErrorKind::Failed,
                    message,
                })
            }
        };
        fetch_for(
            &*self.git,
            self.host(),
            &repo,
            actor,
            GitOperationKind::Fetch,
            project,
            within,
        )
        .await
        .first_failure()
    }
}

#[cfg(test)]
mod tests {
    use crate::application::testing::{alice, denying, fixture, ALICE_GIT_ENV};
    use crate::application::WorkspaceError;
    use crate::domain::branches::{FetchError, FetchErrorKind};
    use pdo_kernel::extension_host::{GitAddress, GitCredentials, GitOperationKind};
    use pdo_kernel::{Actor, Verb};
    use std::time::Duration;

    #[tokio::test]
    async fn the_fetch_runs_with_the_credentials_provided_for_the_actor() {
        let f = fixture();
        f.projects
            .seed(crate::domain::project::Project::named("a", "Alpha"));
        f.workspace
            .add_project_member(&Actor::LocalOperator, "a", "/repo")
            .await
            .unwrap();
        f.workspace.fetch_remotes(&alice(), "/repo").await.unwrap();
        let asked = f.host.git_asked();
        assert_eq!(asked.len(), 1);
        assert_eq!(
            (&asked[0].actor, asked[0].kind, asked[0].project.as_deref()),
            (&alice(), GitOperationKind::Fetch, Some("a"))
        );
        assert_eq!(asked[0].url, "https://me:token@example.com/acme/repo.git");
        let used = f.git.credentials();
        assert_eq!(
            used[0].env.get(ALICE_GIT_ENV.0).map(String::as_str),
            Some(ALICE_GIT_ENV.1)
        );
    }

    #[tokio::test]
    async fn a_refused_fetch_names_whose_credentials() {
        let f = fixture();
        f.git.fail_fetch(FetchError {
            kind: FetchErrorKind::Auth,
            message: "fatal: Authentication failed".into(),
        });
        let mine = f.workspace.fetch_remotes(&alice(), "/repo").await.unwrap();
        assert_eq!(
            mine.fetch_error.unwrap().message,
            "The credentials provided for Alice were refused for example.com: fatal: Authentication failed"
        );
        let daemon = f
            .workspace
            .fetch_remotes(&Actor::LocalOperator, "/repo")
            .await
            .unwrap();
        assert!(daemon
            .fetch_error
            .unwrap()
            .message
            .starts_with("The daemon's git credentials were refused for example.com: "));
        assert_eq!(f.git.credentials()[1], GitCredentials::daemon());
    }

    /// `/two`: `origin` on example.com, `second` on forge-b.
    #[tokio::test]
    async fn each_remote_is_read_with_the_credentials_asked_for_its_own_address() {
        let f = fixture();
        f.workspace.fetch_remotes(&alice(), "/two").await.unwrap();
        let asked: Vec<_> = f.host.git_asked().into_iter().map(|op| op.url).collect();
        assert_eq!(
            asked,
            [
                "https://example.com/acme/two.git",
                "https://forge-b/acme/two.git"
            ]
        );
        assert_eq!(f.git.credentials().len(), 2);
        assert_eq!(f.git.fetched(), vec!["/two".to_string()], "one fetch");
    }

    #[tokio::test]
    async fn an_operation_says_the_written_address_and_every_other_one_the_fetch_reaches() {
        let f = fixture();
        f.git.rewrite("https://forge-b/", "ssh://git@mirror/");
        f.git.with_submodule("https://forge-c/lib.git");
        f.workspace.fetch_remotes(&alice(), "/two").await.unwrap();
        let origin = GitAddress::new("https://example.com/acme/two.git");
        let second = GitAddress::new("https://forge-b/acme/two.git")
            .rewritten_to("ssh://git@mirror/acme/two.git");
        let lib = GitAddress::new("https://forge-c/lib.git");
        let asked = f.host.git_asked();
        assert_eq!(asked.len(), 2);
        assert_eq!(asked[0].url, origin.written);
        assert_eq!(asked[0].address, Some(origin.clone()));
        assert_eq!(asked[0].other_addresses, [second.clone(), lib.clone()]);
        // `url` stays what it was: where git goes.
        assert_eq!(asked[1].url, "ssh://git@mirror/acme/two.git");
        assert_eq!(asked[1].address, Some(second));
        assert_eq!(asked[1].other_addresses, [origin, lib]);
    }

    #[tokio::test]
    async fn a_failure_names_the_host_git_went_to() {
        let f = fixture();
        f.git.rewrite("https://forge-b/", "https://mirror/");
        f.git.fail_remote("second", refused());
        let host = async |actor: &Actor| {
            let list = f.workspace.fetch_remotes(actor, "/two").await.unwrap();
            list.unread_remotes[0].host.clone()
        };
        assert_eq!(host(&alice()).await, "forge-b", "her variables undo it");
        assert_eq!(host(&Actor::LocalOperator).await, "mirror");
    }

    #[tokio::test]
    async fn a_secondary_remote_that_fails_is_named_beside_a_fresh_list() {
        let f = fixture();
        f.git.fail_remote("second", refused());
        let list = f.workspace.fetch_remotes(&alice(), "/two").await.unwrap();
        assert_eq!(list.fetch_error, None);
        let [second] = list.unread_remotes.as_slice() else {
            panic!("{:?}", list.unread_remotes);
        };
        assert_eq!(
            (second.remote.as_str(), second.host.as_str()),
            ("second", "forge-b")
        );
        assert!(
            second
                .message
                .starts_with("The credentials provided for Alice were refused for forge-b: "),
            "{}",
            second.message
        );
    }

    #[tokio::test]
    async fn a_named_branch_is_refused_when_its_own_remote_was_not_read() {
        let f = fixture();
        f.git.fail_remote("second", refused());
        let cut = |branch: &'static str| {
            let workspace = &f.workspace;
            async move {
                workspace
                    .named_source_after_fetch(&alice(), "/two", branch, None)
                    .await
            }
        };
        let refusal = cut("second/feature").await.unwrap().unwrap_err();
        assert!(
            refusal
                .reason
                .contains("`second` (https://forge-b/acme/two.git)"),
            "{}",
            refusal.reason
        );
        let started = cut("origin/main").await.unwrap().unwrap();
        assert_eq!(started.unread[0].remote, "second");
    }

    #[tokio::test]
    async fn a_named_branch_is_cut_without_a_fetch_when_one_remote_or_none_can_matter() {
        let f = fixture();
        for (repo, branch) in [
            ("/two", "feature"),
            ("/two", "origin"),
            ("/repo", "origin/main"),
            ("relative", "origin/main"),
        ] {
            let cut = f
                .workspace
                .named_source_after_fetch(&alice(), repo, branch, None)
                .await;
            assert_eq!(cut, None, "{repo} {branch}");
        }
        assert!(f.git.fetched().is_empty());
    }

    #[tokio::test]
    async fn the_default_source_needs_the_remote_it_comes_from() {
        let f = fixture();
        f.git.fail_remote("second", refused());
        let default = |fixed: Option<&'static str>| {
            let workspace = &f.workspace;
            async move {
                workspace
                    .default_source_after_fetch(&alice(), "/two", fixed, None)
                    .await
                    .unwrap()
            }
        };
        let (source, cut) = default(None).await;
        assert_eq!(source.name, "origin/main");
        assert_eq!(cut.unwrap().unread.len(), 1);
        f.git.fail_remote("origin", refused());
        assert!(default(None).await.1.is_err());
    }

    fn refused() -> FetchError {
        FetchError {
            kind: FetchErrorKind::Auth,
            message: "fatal: Authentication failed".into(),
        }
    }

    #[tokio::test]
    async fn a_refresh_runs_for_its_actor_in_its_projet_within_its_bound() {
        let f = fixture();
        let within = Duration::from_secs(10);
        let error = f
            .workspace
            .refresh_remotes(&alice(), "/repo", Some("a"), within)
            .await;
        assert_eq!(error, None);
        let asked = f.host.git_asked();
        assert_eq!(asked.len(), 1);
        assert_eq!(
            (&asked[0].actor, asked[0].kind, asked[0].project.as_deref()),
            (&alice(), GitOperationKind::Fetch, Some("a"))
        );
        assert_eq!(
            f.git.credentials()[0]
                .env
                .get(ALICE_GIT_ENV.0)
                .map(String::as_str),
            Some(ALICE_GIT_ENV.1)
        );
        assert!(f.host.asked().is_empty(), "the archive was authorized");

        // Nobody provides any for the operator: the daemon's.
        f.workspace
            .refresh_remotes(&Actor::LocalOperator, "/repo", None, within)
            .await;
        assert_eq!(f.git.credentials()[1], GitCredentials::daemon());
        assert_eq!(f.git.bounds(), [within, within]);

        let invalid = f
            .workspace
            .refresh_remotes(&alice(), "relative", None, within)
            .await;
        assert_eq!(invalid.unwrap().kind, FetchErrorKind::Failed);
        assert_eq!(f.git.fetched().len(), 2);
    }

    /// A branch may be merged on any remote: the archive says that one of
    /// them was not read, though `origin` was.
    #[tokio::test]
    async fn a_refresh_says_the_failure_of_a_secondary_remote() {
        let f = fixture();
        f.git.fail_remote("second", refused());
        let error = f
            .workspace
            .refresh_remotes(&alice(), "/two", None, Duration::from_secs(10))
            .await
            .unwrap();
        assert!(error.message.contains("forge-b"), "{}", error.message);
    }

    #[tokio::test]
    async fn a_failed_fetch_still_answers_the_list() {
        let f = fixture();
        f.git.fail_fetch(FetchError {
            kind: FetchErrorKind::Network,
            message: "offline".into(),
        });
        let list = f
            .workspace
            .fetch_remotes(&Actor::LocalOperator, "/repo")
            .await
            .unwrap();
        assert_eq!(list.fetch_error.unwrap().kind, FetchErrorKind::Network);
        assert_eq!(list.branches.len(), 1);
        assert_eq!(f.git.fetched(), vec!["/repo".to_string()]);
    }

    #[tokio::test]
    async fn a_path_that_is_not_a_repository_is_invalid_and_never_fetched() {
        let f = fixture();
        let err = f
            .workspace
            .fetch_remotes(&Actor::LocalOperator, "relative")
            .await
            .unwrap_err();
        assert!(matches!(err, WorkspaceError::Invalid(_)));
        assert!(f.git.fetched().is_empty());
    }

    #[tokio::test]
    async fn a_refusal_fetches_nothing() {
        let f = denying("offline policy");
        let err = f
            .workspace
            .fetch_remotes(&Actor::LocalOperator, "/repo")
            .await
            .unwrap_err();
        assert!(matches!(err, WorkspaceError::Denied(_)));
        assert!(f.git.fetched().is_empty());
        assert_eq!(f.host.asked()[0].verb, Verb::Action("fetch".into()));
    }

    #[tokio::test]
    async fn a_fetch_is_in_the_projet_owning_the_repository() {
        let f = fixture();
        f.projects
            .seed(crate::domain::project::Project::named("a", "Alpha"));
        f.workspace
            .add_project_member(&Actor::LocalOperator, "a", "/repo")
            .await
            .unwrap();
        f.workspace
            .fetch_remotes(&Actor::LocalOperator, "/repo")
            .await
            .unwrap();
        f.workspace
            .fetch_remotes(&Actor::LocalOperator, "/elsewhere")
            .await
            .unwrap();
        let asked: Vec<_> = f
            .host
            .asked()
            .into_iter()
            .filter(|o| !o.is_read())
            .collect();
        assert_eq!(asked[0].projects, vec!["a".to_string()], "the member's add");
        assert_eq!(asked[1].projects, vec!["a".to_string()]);
        assert!(asked[2].is_outside_projects());
    }
}
