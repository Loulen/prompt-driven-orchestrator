//! The declared variables of the instance, of a Projet and of a Run: read
//! (masked for the API, whole for a session's launch) and written, each write
//! checked against the reserved names (ADR draft « les variables
//! d'environnement déclarées »).

use pdo_kernel::{Actor, Operation, ResourceKind, Verb};

use crate::domain::declared_env::{self, DeclaredVar, EnvOwner};

use super::error::{WorkspaceError, WorkspaceResult};
use super::ports::StorageError;
use super::workspace::Workspace;

impl Workspace {
    /// The layer of `owner` as stored, the secrets' values included: what a
    /// session's launch merges. Never for the API ([`Self::declared_env_view`]).
    pub async fn declared_env(&self, owner: &EnvOwner) -> WorkspaceResult<Vec<DeclaredVar>> {
        Ok(self
            .declared_env
            .load(owner)
            .await
            .map_err(|e| StorageError(format!("failed to load the declared variables: {e}")))?)
    }

    /// The layer of `owner` as the API reads it: each secret without its value.
    /// An unknown Projet is not found.
    pub async fn declared_env_view(&self, owner: &EnvOwner) -> WorkspaceResult<Vec<DeclaredVar>> {
        if let EnvOwner::Project(id) = owner {
            self.existing_project(id).await?;
        }
        Ok(declared_env::masked(&self.declared_env(owner).await?))
    }

    /// Replace the layer of the instance or of a Projet, once authorized. A
    /// refused name is `Invalid` before anything is written; a secret sent without a value
    /// keeps its stored one. Hands back the layer as the API reads it.
    pub async fn save_declared_env(
        &self,
        actor: &Actor,
        owner: EnvOwner,
        vars: Vec<DeclaredVar>,
    ) -> WorkspaceResult<Vec<DeclaredVar>> {
        let operation = match &owner {
            EnvOwner::Instance => Operation::new(ResourceKind::InstanceSettings, Verb::Update),
            EnvOwner::Project(id) => {
                self.existing_project(id).await?;
                Operation::new(ResourceKind::Project, Verb::Update).on(id)
            }
            EnvOwner::Run(_) => {
                return Err(WorkspaceError::Invalid(
                    "a Run's variables are given at its creation".into(),
                ))
            }
        };
        self.authorize(actor, operation)?;
        let stored = self.declared_env(&owner).await?;
        let next = declared_env::to_store(vars, &stored).map_err(WorkspaceError::Invalid)?;
        self.write_declared_env(&owner, &next).await?;
        if let EnvOwner::Project(id) = &owner {
            self.events.project_changed(id).await;
        }
        Ok(declared_env::masked(&next))
    }

    /// Store the layer a Run is created with. The Run's creation is the
    /// authorized Operation: this only checks the names.
    pub async fn save_run_env(&self, run_id: &str, vars: Vec<DeclaredVar>) -> WorkspaceResult<()> {
        let next = declared_env::to_store(vars, &[]).map_err(WorkspaceError::Invalid)?;
        self.write_declared_env(&EnvOwner::Run(run_id.to_string()), &next)
            .await
    }

    async fn write_declared_env(
        &self,
        owner: &EnvOwner,
        vars: &[DeclaredVar],
    ) -> WorkspaceResult<()> {
        Ok(self
            .declared_env
            .save(owner, vars)
            .await
            .map_err(|e| StorageError(format!("failed to save the declared variables: {e}")))?)
    }

    async fn existing_project(&self, id: &str) -> WorkspaceResult<()> {
        let project = self
            .projects
            .get(id)
            .await
            .map_err(|e| StorageError(format!("failed to load project {id}: {e}")))?;
        project.map(|_| ()).ok_or(WorkspaceError::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::testing::{denying, fixture};
    use crate::domain::project::Project;

    #[tokio::test]
    async fn the_instance_and_a_projet_store_their_layer_and_read_it_masked() {
        let f = fixture();
        f.projects.seed(Project::named("p1", "Front"));
        let actor = Actor::LocalOperator;
        f.workspace
            .save_declared_env(
                &actor,
                EnvOwner::Instance,
                vec![DeclaredVar::plain("FOO", "a")],
            )
            .await
            .unwrap();
        let saved = f
            .workspace
            .save_declared_env(
                &actor,
                EnvOwner::Project("p1".into()),
                vec![
                    DeclaredVar::plain("FOO", "b"),
                    DeclaredVar::secret("TOKEN", "s3cr3t"),
                ],
            )
            .await
            .unwrap();
        assert_eq!(saved[1].value, None, "a secret is never handed back");
        let project = EnvOwner::Project("p1".into());
        let view = f.workspace.declared_env_view(&project).await.unwrap();
        assert_eq!(view[0], DeclaredVar::plain("FOO", "b"));
        assert_eq!((view[1].value.as_deref(), view[1].secret), (None, true));
        let whole = f.workspace.declared_env(&project).await.unwrap();
        assert_eq!(whole[1].value.as_deref(), Some("s3cr3t"));
        assert_eq!(f.events.changed(), vec!["p1".to_string()]);
        let instance = f
            .workspace
            .declared_env_view(&EnvOwner::Instance)
            .await
            .unwrap();
        assert_eq!(instance, vec![DeclaredVar::plain("FOO", "a")]);
    }

    #[tokio::test]
    async fn a_secret_saved_again_without_value_keeps_it() {
        let f = fixture();
        let actor = Actor::LocalOperator;
        let owner = EnvOwner::Instance;
        f.workspace
            .save_declared_env(
                &actor,
                owner.clone(),
                vec![DeclaredVar::secret("TOKEN", "s3cr3t")],
            )
            .await
            .unwrap();
        let resent = DeclaredVar {
            name: "TOKEN".into(),
            value: None,
            secret: true,
        };
        f.workspace
            .save_declared_env(&actor, owner.clone(), vec![resent])
            .await
            .unwrap();
        let whole = f.workspace.declared_env(&owner).await.unwrap();
        assert_eq!(whole, vec![DeclaredVar::secret("TOKEN", "s3cr3t")]);
    }

    #[tokio::test]
    async fn a_reserved_name_is_refused_at_every_layer_and_nothing_is_written() {
        let f = fixture();
        f.projects.seed(Project::named("p1", "Front"));
        let actor = Actor::LocalOperator;
        for owner in [EnvOwner::Instance, EnvOwner::Project("p1".into())] {
            let err = f
                .workspace
                .save_declared_env(
                    &actor,
                    owner.clone(),
                    vec![DeclaredVar::plain("PDO_RUN_ID", "x")],
                )
                .await
                .unwrap_err();
            assert!(
                matches!(&err, WorkspaceError::Invalid(m) if m.contains("PDO_RUN_ID")),
                "{err:?}"
            );
            assert!(f.workspace.declared_env(&owner).await.unwrap().is_empty());
        }
        let err = f
            .workspace
            .save_run_env("r1", vec![DeclaredVar::plain("HOME", "/x")])
            .await
            .unwrap_err();
        assert!(matches!(err, WorkspaceError::Invalid(_)));
        f.workspace
            .save_run_env("r1", vec![DeclaredVar::plain("GREETING", "run")])
            .await
            .unwrap();
        assert_eq!(
            f.workspace
                .declared_env(&EnvOwner::Run("r1".into()))
                .await
                .unwrap(),
            vec![DeclaredVar::plain("GREETING", "run")]
        );
    }

    #[tokio::test]
    async fn an_unknown_projet_is_not_found_and_the_instance_is_an_instance_settings_operation() {
        let f = fixture();
        let err = f
            .workspace
            .declared_env_view(&EnvOwner::Project("nope".into()))
            .await
            .unwrap_err();
        assert_eq!(err, WorkspaceError::NotFound);
        let f = denying("no");
        let err = f
            .workspace
            .save_declared_env(&Actor::LocalOperator, EnvOwner::Instance, vec![])
            .await
            .unwrap_err();
        assert!(matches!(err, WorkspaceError::Denied(_)));
        assert_eq!(f.host.asked()[0].resource, ResourceKind::InstanceSettings);
    }

    #[tokio::test]
    async fn a_deleted_projet_takes_its_variables_with_it() {
        let f = fixture();
        f.projects.seed(Project::named("p1", "Front"));
        let actor = Actor::LocalOperator;
        let owner = EnvOwner::Project("p1".into());
        f.workspace
            .save_declared_env(&actor, owner.clone(), vec![DeclaredVar::secret("T", "s")])
            .await
            .unwrap();
        f.workspace.delete_project(&actor, "p1").await.unwrap();
        assert!(f.workspace.declared_env(&owner).await.unwrap().is_empty());
    }
}
