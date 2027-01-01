//! The run context's ports over the upstream contexts it reads: the declared
//! wait of the session context and what its Agents de support read, the Projets of the workspace context, the bank
//! and the delivery of the skill context.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use pdo_session::domain::declared_wait::WaitRefusal;
use pdo_session::Session;
use pdo_skill::domain::delivery::SkippedSkill;
use pdo_skill::domain::selection::ActiveSkill;
use pdo_skill::Skills;
use pdo_workspace::application::Workspace;
use pdo_workspace::domain::declared_env::{DeclaredVar, EnvOwner};
use pdo_workspace::domain::project::Project;
use pdo_workspace::domain::provisioning::{ProvisioningRules, ScopedRules};
use pdo_workspace::domain::remote_reads::CutOutcome;

use crate::application::ports::{
    BoxFuture, DeclaredWaits, NodeSkills, Projects, SupportInstructions,
};

/// The declared wait, over the session context.
pub struct SessionWaits(pub Arc<Session>);

impl DeclaredWaits for SessionWaits {
    fn on_completion_not_released<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.0
                .declare_wait()
                .on_completion_not_released(run_id, node_id, iter)
                .await
        })
    }

    fn on_swept_turn_end<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.0
                .declare_wait()
                .on_swept_turn_end(run_id, node_id, iter)
                .await
        })
    }

    fn on_secret_requested<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
        name: &'a str,
    ) -> BoxFuture<'a, Result<(), WaitRefusal>> {
        Box::pin(async move {
            self.0
                .declare_wait()
                .on_secret_requested(run_id, node_id, iter, name)
                .await
                .map(|_| ())
        })
    }
}

/// The Projets, over the workspace context.
pub struct WorkspaceProjects(pub Arc<Workspace>);

impl Projects for WorkspaceProjects {
    fn project<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<Option<Project>, String>> {
        Box::pin(async move { self.0.project(id).await.map_err(|e| e.to_string()) })
    }

    fn holding<'a>(&'a self, path: &'a str) -> BoxFuture<'a, Result<Vec<Project>, String>> {
        Box::pin(async move {
            self.0
                .projects_holding(path)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn provisioning_rules<'a>(
        &'a self,
        project: Option<&'a str>,
        run: ProvisioningRules,
    ) -> BoxFuture<'a, Result<Vec<ScopedRules>, String>> {
        Box::pin(async move {
            self.0
                .scoped_provisioning_rules(project, run, ProvisioningRules::default())
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn declared_env<'a>(
        &'a self,
        owner: &'a EnvOwner,
    ) -> BoxFuture<'a, Result<Vec<DeclaredVar>, String>> {
        Box::pin(async move {
            self.0
                .declared_env(owner)
                .await
                .map_err(|e| format!("{e:?}"))
        })
    }

    fn default_source_after_fetch<'a>(
        &'a self,
        actor: &'a pdo_kernel::Actor,
        path: &'a str,
        fixed: Option<&'a str>,
        project: Option<&'a str>,
    ) -> BoxFuture<
        'a,
        Option<(
            pdo_workspace::domain::default_source::DefaultSource,
            CutOutcome,
        )>,
    > {
        Box::pin(async move {
            self.0
                .default_source_after_fetch(actor, path, fixed, project)
                .await
        })
    }

    fn named_source_after_fetch<'a>(
        &'a self,
        actor: &'a pdo_kernel::Actor,
        path: &'a str,
        branch: &'a str,
        project: Option<&'a str>,
    ) -> BoxFuture<'a, Option<CutOutcome>> {
        Box::pin(async move {
            self.0
                .named_source_after_fetch(actor, path, branch, project)
                .await
        })
    }

    fn refresh_remotes<'a>(
        &'a self,
        actor: &'a pdo_kernel::Actor,
        path: &'a str,
        project: Option<&'a str>,
        within: std::time::Duration,
    ) -> BoxFuture<'a, Option<pdo_workspace::domain::branches::FetchError>> {
        Box::pin(self.0.refresh_remotes(actor, path, project, within))
    }

    fn save_run_env<'a>(
        &'a self,
        run_id: &'a str,
        vars: Vec<DeclaredVar>,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.0
                .save_run_env(run_id, vars)
                .await
                .map_err(|e| format!("{e:?}"))
        })
    }
}

/// The bank and the delivery, over the skill context.
pub struct ContextSkills(pub Arc<Skills>);

impl NodeSkills for ContextSkills {
    fn bank_names(&self) -> BoxFuture<'_, BTreeMap<String, String>> {
        Box::pin(async move { self.0.bank_names().await.unwrap_or_default() })
    }

    fn deliver(
        &self,
        worktree: &Path,
        run_dir: &Path,
        run_id: &str,
        skills: &[ActiveSkill],
    ) -> anyhow::Result<Vec<SkippedSkill>> {
        self.0.deliver(worktree, run_dir, run_id, skills)
    }

    fn withdraw(&self, repo_root: &Path, run_id: &str) -> anyhow::Result<()> {
        self.0.withdraw(repo_root, run_id)
    }
}

/// What the session context writes for an Agent de support.
pub struct SessionSupport(pub Arc<Session>);

impl SupportInstructions for SessionSupport {
    fn instructions<'a>(
        &'a self,
        dir: &'a Path,
        away: bool,
    ) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move { self.0.support().instructions(dir, away).await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::Projects;
    use pdo_workspace::adapters::{fs, git, sqlite};
    use pdo_workspace::application::ports::{
        ClonesFolder, ProjectDeletions, ProjectEvents, ProjectRepository, SkillSelections,
        StoreResult,
    };
    use pdo_workspace::application::WorkspacePorts;
    use pdo_workspace::domain::project::StoredSetting;

    struct Silent;
    impl ProjectEvents for Silent {
        fn project_changed<'a>(&'a self, _project_id: &'a str) -> BoxFuture<'a, ()> {
            Box::pin(async {})
        }
    }
    impl ProjectDeletions for Silent {
        fn project_deleted<'a>(&'a self, _project_id: &'a str) -> BoxFuture<'a, ()> {
            Box::pin(async {})
        }
    }
    impl SkillSelections for Silent {
        fn refusal<'a>(
            &'a self,
            _current: Option<&'a StoredSetting>,
            _next: &'a StoredSetting,
        ) -> BoxFuture<'a, StoreResult<Option<String>>> {
            Box::pin(async { Ok(None) })
        }
    }

    impl ClonesFolder for Silent {
        fn folder(&self) -> BoxFuture<'_, Result<std::path::PathBuf, String>> {
            Box::pin(async { Err("no clones here".into()) })
        }
        fn home(&self) -> Option<std::path::PathBuf> {
            None
        }
    }

    /// Stage 3: the Projets as the workspace context stores them in SQLite,
    /// read back through the run context's port.
    #[tokio::test]
    async fn the_projets_are_read_from_the_workspaces_own_store() {
        let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlite::init(&db).await.unwrap();
        let store = Arc::new(sqlite::SqliteProjects::new(db.clone()));
        let workspace = Arc::new(Workspace::new(
            WorkspacePorts {
                projects: store.clone(),
                provisioning: Arc::new(sqlite::SqliteProvisioningRules::new(db.clone())),
                declared_env: Arc::new(sqlite::SqliteDeclaredEnv::new(db.clone())),
                recent: Arc::new(sqlite::SqliteRecentRepositories::new(db.clone())),
                events: Arc::new(Silent),
                deletions: Arc::new(Silent),
                git: Arc::new(git::GitCli),
                source_tree: Arc::new(fs::FsSourceTree),
                files: Arc::new(fs::FsBrowser::new("/")),
                clones_folder: Arc::new(Silent),
                skills: Arc::new(Silent),
            },
            Arc::new(pdo_kernel::extension_host::NoExtensions),
        ));
        let project = store.create("Alpha").await.unwrap();
        store.add_member(&project.id, "/repos/front").await.unwrap();
        store.set_harness(&project.id, Some("codex")).await.unwrap();
        store
            .set_agent_choice(
                &project.id,
                Some(StoredSetting("{\"kind\":\"inherit\"}".into())),
            )
            .await
            .unwrap();

        let projects = WorkspaceProjects(workspace);
        let read = projects.project(&project.id).await.unwrap().unwrap();
        assert_eq!(read.members, vec!["/repos/front".to_string()]);
        assert_eq!(read.harness.as_deref(), Some("codex"));
        assert!(projects.project("prj-none").await.unwrap().is_none());
    }
}
