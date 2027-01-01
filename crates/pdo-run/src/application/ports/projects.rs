//! The Projets a Run is launched in, as the run context reaches the
//! workspace context (ADR-0087).

use std::time::Duration;

use pdo_kernel::Actor;
use pdo_workspace::domain::branches::{FetchError, FetchErrorKind};
use pdo_workspace::domain::declared_env::{DeclaredVar, EnvOwner};
use pdo_workspace::domain::default_source::DefaultSource;
use pdo_workspace::domain::project::Project;
use pdo_workspace::domain::provisioning::{ProvisioningRules, ScopedRules};
use pdo_workspace::domain::remote_reads::CutOutcome;

use super::BoxFuture;

/// The Projets a Run is launched in (the workspace context, ADR-0087).
pub trait Projects: Send + Sync {
    /// The Projet `id`; `None` when there is none.
    fn project<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<Option<Project>, String>>;
    /// The Projets holding the repository `path` (any of its spellings,
    /// `/repo/` and `/repo/.` standing for `/repo`), in the order it joined
    /// them; none when it is no member.
    fn holding<'a>(&'a self, path: &'a str) -> BoxFuture<'a, Result<Vec<Project>, String>>;
    /// The provisioning rules a Run launched in `project` freezes: the
    /// instance's, the Projet's, then `run`'s own (ADR-0063).
    fn provisioning_rules<'a>(
        &'a self,
        project: Option<&'a str>,
        run: ProvisioningRules,
    ) -> BoxFuture<'a, Result<Vec<ScopedRules>, String>>;
    /// The declared variables `owner` stores (the instance, a Projet, a Run),
    /// the secrets' values included: read fresh at each session's launch
    /// (CORE-382). None by default.
    fn declared_env<'a>(
        &'a self,
        _owner: &'a EnvOwner,
    ) -> BoxFuture<'a, Result<Vec<DeclaredVar>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// The default branche source of the repository at `path` after a fetch
    /// for `actor` in `project` (CORE-380), `fixed` being the branch it
    /// fixes there, and whether a Run may be cut from it; `None` when `path`
    /// is no repository. The workspace context fetches and reads git: the decision
    /// side never does (CORE-387). None by default.
    fn default_source_after_fetch<'a>(
        &'a self,
        _actor: &'a Actor,
        _path: &'a str,
        _fixed: Option<&'a str>,
        _project: Option<&'a str>,
    ) -> BoxFuture<'a, Option<(DefaultSource, CutOutcome)>> {
        Box::pin(async { None })
    }
    /// Whether a Run may be cut from `branch`, named in the repository at
    /// `path`, after a fetch for `actor` in `project`; `None` when it is cut
    /// as it is, without one. None by default.
    fn named_source_after_fetch<'a>(
        &'a self,
        _actor: &'a Actor,
        _path: &'a str,
        _branch: &'a str,
        _project: Option<&'a str>,
    ) -> BoxFuture<'a, Option<CutOutcome>> {
        Box::pin(async { None })
    }
    /// Refresh the remote-tracking refs of the repository at `path` by a
    /// fetch for `actor` in `project`, ending `within` that long; `None` on
    /// success, else why they are as old as the last fetch. By default, as a
    /// repository without remote: nothing to refresh.
    fn refresh_remotes<'a>(
        &'a self,
        _actor: &'a Actor,
        _path: &'a str,
        _project: Option<&'a str>,
        _within: Duration,
    ) -> BoxFuture<'a, Option<FetchError>> {
        Box::pin(async {
            Some(FetchError {
                kind: FetchErrorKind::NoRemote,
                message: "this repository has no remote".into(),
            })
        })
    }
    /// Store the Run layer `vars` of the Run `run_id`, at its creation.
    fn save_run_env<'a>(
        &'a self,
        _run_id: &'a str,
        _vars: Vec<DeclaredVar>,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}
