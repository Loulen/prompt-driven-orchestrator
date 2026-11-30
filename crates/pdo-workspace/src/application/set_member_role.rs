//! Set the **Rôle de dépôt** of a member repository (CONTEXT.md): the
//! default primary, included by default with its mode, or not included; and
//! the **branche source** it fixes for the Runs of its Projet (ADR
//! draft-la-branche-source-par-defaut-est-distante).

use pdo_kernel::{Actor, Operation, ResourceKind, Verb};

use crate::domain::launch_defaults::RepoRole;
use crate::domain::project::{member_branch, Project};

use super::error::{WorkspaceError, WorkspaceResult};
use super::ports::StorageError;
use super::workspace::Workspace;

impl Workspace {
    /// Give `path`, a member of the Projet `id`, the role `role`.
    ///
    /// - **Primary**: it becomes the default primary, and the former one is
    ///   included by default, writable (a Projet keeps one primary).
    /// - **Included** or **not included**: refused on the primary itself,
    ///   which a Projet cannot lose: make another member primary first.
    pub async fn set_project_member_role(
        &self,
        actor: &Actor,
        id: &str,
        path: &str,
        role: RepoRole,
    ) -> WorkspaceResult<Project> {
        let failed = |what: &'static str| {
            move |e: StorageError| StorageError(format!("failed to {what} project {id}: {e}"))
        };
        let path = path.trim();
        let Some(project) = self.projects.get(id).await.map_err(failed("load"))? else {
            return Err(WorkspaceError::NotFound);
        };
        let Some(current) = project.role_of(path) else {
            return Err(WorkspaceError::Invalid(format!(
                "`{path}` is not a repository of project {}",
                project.name
            )));
        };
        if current == RepoRole::Primary && role != RepoRole::Primary {
            return Err(WorkspaceError::Invalid(format!(
                "`{path}` is the primary repository of project {}: make another repository \
                 primary first",
                project.name
            )));
        }
        self.authorize(
            actor,
            Operation::new(ResourceKind::Project, Verb::Update).on(id),
        )?;
        match role {
            RepoRole::Primary => {
                if let Some(former) = project.default_primary().filter(|p| *p != path) {
                    self.projects
                        .set_inclusion(id, former, Some(false))
                        .await
                        .map_err(failed("include the former primary of"))?;
                }
                self.projects
                    .set_inclusion(id, path, None)
                    .await
                    .map_err(failed("set the primary of"))?;
                self.projects
                    .set_primary_repo(id, Some(path))
                    .await
                    .map_err(failed("set the primary of"))?;
            }
            RepoRole::Included { read_only } => self
                .projects
                .set_inclusion(id, path, Some(read_only))
                .await
                .map_err(failed("include a repository in"))?,
            RepoRole::NotIncluded => self
                .projects
                .set_inclusion(id, path, None)
                .await
                .map_err(failed("exclude a repository from"))?,
        }
        match self.projects.get(id).await.map_err(failed("reload"))? {
            Some(project) => {
                self.events.project_changed(id).await;
                Ok(project)
            }
            None => Err(WorkspaceError::NotFound),
        }
    }
}

impl Workspace {
    /// Fix the branche source of `path`, a member of the Projet `id`
    /// (`Some(branch)`), or leave it to the default branch of its remote
    /// (`None`, or a blank). A Run launched in the Projet without a branch
    /// is cut from it, its tracking ref first, after a fetch.
    pub async fn set_project_member_branch(
        &self,
        actor: &Actor,
        id: &str,
        path: &str,
        branch: Option<&str>,
    ) -> WorkspaceResult<Project> {
        let failed = |what: &'static str| {
            move |e: StorageError| StorageError(format!("failed to {what} project {id}: {e}"))
        };
        let path = path.trim();
        let branch = member_branch(branch).map_err(WorkspaceError::Invalid)?;
        let Some(project) = self.projects.get(id).await.map_err(failed("load"))? else {
            return Err(WorkspaceError::NotFound);
        };
        if !project.has_member(path) {
            return Err(WorkspaceError::Invalid(format!(
                "`{path}` is not a repository of project {}",
                project.name
            )));
        }
        self.authorize(
            actor,
            Operation::new(ResourceKind::Project, Verb::Update).on(id),
        )?;
        self.projects
            .set_source_branch(id, path, branch)
            .await
            .map_err(failed("set a source branch in"))?;
        match self.projects.get(id).await.map_err(failed("reload"))? {
            Some(project) => {
                self.events.project_changed(id).await;
                Ok(project)
            }
            None => Err(WorkspaceError::NotFound),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::testing::{denying, fixture, Fixture};
    use crate::domain::launch_defaults::{IncludedRepo, LaunchDefaults};

    fn seeded() -> Fixture {
        let f = fixture();
        let mut front = Project::named("p1", "Front");
        front.members = vec!["/r/web".into(), "/r/api".into(), "/r/docs".into()];
        f.projects.seed(front);
        f
    }

    async fn set(f: &Fixture, path: &str, role: RepoRole) -> WorkspaceResult<Project> {
        f.workspace
            .set_project_member_role(&Actor::LocalOperator, "p1", path, role)
            .await
    }

    #[tokio::test]
    async fn two_included_repositories_become_launch_defaults_with_their_modes() {
        let f = seeded();
        set(&f, "/r/docs", RepoRole::Included { read_only: true })
            .await
            .unwrap();
        let project = set(&f, " /r/api ", RepoRole::Included { read_only: false })
            .await
            .unwrap();
        assert_eq!(
            project.launch_defaults(),
            Some(LaunchDefaults {
                primary: "/r/web".into(),
                included: vec![
                    IncludedRepo {
                        path: "/r/api".into(),
                        read_only: false
                    },
                    IncludedRepo {
                        path: "/r/docs".into(),
                        read_only: true
                    },
                ],
            })
        );
        assert_eq!(f.events.changed().len(), 2);
        let project = set(&f, "/r/docs", RepoRole::NotIncluded).await.unwrap();
        assert_eq!(project.role_of("/r/docs"), Some(RepoRole::NotIncluded));
    }

    #[tokio::test]
    async fn a_new_primary_leaves_the_former_one_included_writable() {
        let f = seeded();
        set(&f, "/r/api", RepoRole::Included { read_only: true })
            .await
            .unwrap();
        let project = set(&f, "/r/api", RepoRole::Primary).await.unwrap();
        assert_eq!(project.role_of("/r/api"), Some(RepoRole::Primary));
        assert_eq!(
            project.role_of("/r/web"),
            Some(RepoRole::Included { read_only: false })
        );
        assert_eq!(project.primary_repo.as_deref(), Some("/r/api"));
    }

    #[tokio::test]
    async fn the_primary_cannot_be_demoted_and_a_stranger_has_no_role() {
        let f = seeded();
        let err = set(&f, "/r/web", RepoRole::NotIncluded).await.unwrap_err();
        assert!(
            matches!(&err, WorkspaceError::Invalid(m) if m.contains("primary")),
            "{err:?}"
        );
        let err = set(&f, "/r/else", RepoRole::Primary).await.unwrap_err();
        assert!(matches!(err, WorkspaceError::Invalid(_)), "{err:?}");
        let err = f
            .workspace
            .set_project_member_role(&Actor::LocalOperator, "nope", "/r/web", RepoRole::Primary)
            .await
            .unwrap_err();
        assert_eq!(err, WorkspaceError::NotFound);
        assert!(f.events.changed().is_empty());
    }

    #[tokio::test]
    async fn the_operation_targets_the_projet_and_a_refusal_writes_nothing() {
        let f = denying("read only");
        let mut front = Project::named("p1", "Front");
        front.members = vec!["/r/web".into(), "/r/api".into()];
        f.projects.seed(front);
        let err = set(&f, "/r/api", RepoRole::Included { read_only: false })
            .await
            .unwrap_err();
        assert!(matches!(err, WorkspaceError::Denied(_)));
        assert!(f.projects.all()[0].included.is_empty());
        let asked = f.host.asked();
        assert_eq!(asked[0].target.as_deref(), Some("p1"));
        assert_eq!(asked[0].verb, Verb::Update);
    }

    #[tokio::test]
    async fn a_member_fixes_its_branch_and_a_blank_gives_it_back_to_the_remote() {
        let f = seeded();
        let project = f
            .workspace
            .set_project_member_branch(&Actor::LocalOperator, "p1", " /r/api ", Some(" develop "))
            .await
            .unwrap();
        assert_eq!(project.source_branch_of("/r/api"), Some("develop"));
        assert_eq!(project.source_branch_of("/r/web"), None);
        let project = f
            .workspace
            .set_project_member_branch(&Actor::LocalOperator, "p1", "/r/api", Some(" "))
            .await
            .unwrap();
        assert_eq!(project.source_branch_of("/r/api"), None);
        assert_eq!(f.events.changed().len(), 2);
    }

    #[tokio::test]
    async fn a_branch_is_refused_off_a_member_on_a_bad_name_or_without_the_right() {
        let f = seeded();
        let err = f
            .workspace
            .set_project_member_branch(&Actor::LocalOperator, "p1", "/r/else", Some("main"))
            .await
            .unwrap_err();
        assert!(matches!(err, WorkspaceError::Invalid(_)), "{err:?}");
        let err = f
            .workspace
            .set_project_member_branch(&Actor::LocalOperator, "p1", "/r/api", Some("a b"))
            .await
            .unwrap_err();
        assert!(
            matches!(&err, WorkspaceError::Invalid(m) if m.contains("branch")),
            "{err:?}"
        );
        let f = denying("read only");
        let mut front = Project::named("p1", "Front");
        front.members = vec!["/r/web".into()];
        f.projects.seed(front);
        let err = f
            .workspace
            .set_project_member_branch(&Actor::LocalOperator, "p1", "/r/web", Some("develop"))
            .await
            .unwrap_err();
        assert!(matches!(err, WorkspaceError::Denied(_)));
        assert!(f.projects.all()[0].source_branches.is_empty());
    }
}
