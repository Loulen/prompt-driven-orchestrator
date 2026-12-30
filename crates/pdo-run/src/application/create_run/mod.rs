//! Creating a Run (`POST /runs`, `pdo run create`): the one create path the
//! JSON, multipart, CLI, retry and Trigger-fire callers converge on.
//!
//! [`Runs::create_run`] is the gesture of an actor: it refuses an unknown
//! extension id, places the Run in its Projet ([`project`]), asks the
//! Autorisation d'opération (`run` × `create`, and `repository` × `read`
//! for a Run reading the disk: in no Projet, or on a secondary repository
//! outside its Projet), then
//! each extension whose data the request carries (`validate_create`), before
//! any effect. [`Runs::start_run`] is the creation itself, for a caller that
//! has already passed its own gate: a `retry_all` command, a Trigger fire. In
//! order: the session claim (ADR-0064), the repositories ([`target`]), the
//! pipeline, the Projet ([`project`], ADR-0087), the provisioning and the isolation ([`freeze`]), the `RunStarted`
//! payload ([`payload`]), the Run on disk ([`materialize`]), the extensions'
//! attributes, then its start ([`launch`]), or its failure when nothing would
//! start it (CORE-241). A Run its Affectation puts on a provided Runner is
//! answered before that Runner clones it: it is **en préparation**
//! (CORE-441, `crate::application::preparation`).

mod default_branch;
pub mod freeze;
pub(crate) mod launch;
mod materialize;
pub mod naming;
mod no_sandbox;
mod payload;
mod pipeline_copy;
pub(crate) mod project;
pub mod repos;
pub mod request;
mod response;
pub mod target;

use std::sync::Arc;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use pdo_kernel::attributes::{self, Attributes, EntityRef, ExtensionData};
use pdo_kernel::extension_host::CreationRefusal;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::{info, warn};

pub use default_branch::needed_remote_refusal;
pub use materialize::reap_orphan_run_worktree;
pub use request::{
    reject_unknown_create_run_fields, CreateRunRequest, CreateRunResponse, InputFile,
    PatchRunReposRequest, TargetRepoInput, CREATE_RUN_FIELDS,
};

use crate::application::affectation::{assign_new_run, NewRun};
use crate::application::events::emit_run_event;
use crate::application::run_id::generate_run_id;
use crate::application::session_claim::{verify_session_claim, SessionClaim};
use crate::domain::event::EventKind;
use crate::Runs;
use target::Refusal;

impl Runs {
    /// `POST /runs`: create a Run, as `actor`. `session` is the node session
    /// the request claims to come from (ADR-0064): verified, it makes the new
    /// Run a child of that node's Run.
    pub async fn create_run(
        self: &Arc<Self>,
        actor: &Actor,
        mut req: CreateRunRequest,
        attachments: Vec<InputFile>,
        session: Option<SessionClaim>,
    ) -> Response {
        // API 0.9: an extension id nobody installed is a client mistake named
        // like an unknown field, before anything else.
        let installed = self.extensions().installed();
        if let Some(id) = req.extensions.keys().find(|id| !installed.contains(id)) {
            let refusal = CreationRefusal::UnknownExtension {
                id: id.clone(),
                installed,
            };
            return (StatusCode::BAD_REQUEST, Json(refusal.body())).into_response();
        }
        // ADR-0087: the Projet the Run is launched in, before it is asked
        // about — the one its repository is in when the request names none.
        let projects = match self.place_new_run(actor, &mut req, session.as_ref()).await {
            Ok(projects) => projects,
            Err((status, body)) => return (status, Json(body)).into_response(),
        };
        // CORE-383: a Run sans dépôt names no repository, and is launched in a
        // Projet, which carries its Droits — refused before it is asked about.
        if req.no_repo {
            let refusal = target::no_repository(&req).err().or_else(|| {
                projects
                    .is_empty()
                    .then(|| target::bad_request(target::NO_REPO_WITHOUT_PROJECT))
            });
            if let Some((status, body)) = refusal {
                return (status, Json(body)).into_response();
            }
        }
        let operation =
            Operation::new(ResourceKind::Run, Verb::Create).in_projects(projects.clone());
        if let Err(denied) = self.authorize(actor, &operation).await {
            return denied.into_response();
        }
        // A Projet named without a repository: its launch defaults.
        // A Run sans dépôt takes none: it has no repository.
        let takes_no_defaults = session.is_some() || req.no_repo;
        if let Err((status, body)) = self
            .apply_launch_defaults(&mut req, takes_no_defaults)
            .await
        {
            return (status, Json(body)).into_response();
        }
        // Its repositories are its Projet's; outside it, they are read from
        // the disk.
        let reads_disk = match self
            .check_new_run_repositories(&req, session.is_some(), &projects)
            .await
        {
            Ok(reads_disk) => reads_disk,
            Err((status, body)) => return (status, Json(body)).into_response(),
        };
        if reads_disk {
            let disk = Operation::new(ResourceKind::Repository, Verb::Read);
            if let Err(denied) = self.authorize(actor, &disk).await {
                return denied.into_response();
            }
        }
        // The branch each repository is cut from, its remotes read first.
        if let Err((status, body)) = self
            .prepare_source_branches(actor, &mut req, session.is_some())
            .await
        {
            return (status, Json(body)).into_response();
        }
        // Then each extension checks its value, before any effect.
        if let Err(refusal) =
            self.extensions()
                .validate_create(actor, &ResourceKind::Run, &req.extensions)
        {
            return (StatusCode::BAD_REQUEST, Json(refusal.body())).into_response();
        }
        req.created_by = Some(actor.clone());
        self.create_run_response(req, attachments, session).await
    }

    /// Stamp the extensions' attributes on the Run `run_id`, which `actor` just
    /// created, each extension handed its value of `data`. Returns them.
    async fn stamp_run(&self, actor: &Actor, run_id: &str, data: &ExtensionData) -> Attributes {
        let entity = EntityRef::new(ResourceKind::Run, run_id);
        attributes::stamp_with(self.extensions(), actor, entity, data).await
    }

    /// Create and start a Run, returning its id or the `(status, body)` of the
    /// refusal. A caller that has passed its own gate calls this directly: the
    /// Trigger fire reads the id for its `triggered_by` provenance, with
    /// `session: None` — a fired Run is always a root (a Trigger is not a node
    /// session).
    pub async fn start_run(
        self: &Arc<Self>,
        req: CreateRunRequest,
        attachments: Vec<InputFile>,
        session: Option<SessionClaim>,
    ) -> Result<String, Refusal> {
        // ADR-0064: provenance is mechanical. Verify the session claim FIRST —
        // before any effect (worktree, snapshots, event) — and keep the parent's
        // projected state: the child's project defaults to it when the request
        // names none.
        let parent = match &session {
            Some(claim) => Some(verify_session_claim(self, claim).await?),
            None => None,
        };
        // CORE-382: a reserved name in the Run layer is refused before any effect.
        let env = pdo_workspace::domain::declared_env::to_store(req.env.clone(), &[])
            .map_err(target::bad_request)?;
        // CORE-383: a Run sans dépôt, asked for, has no repository to resolve.
        let target = if req.no_repo {
            target::no_repository(&req)?;
            None
        } else {
            Some(target::resolve(self, &req, parent.as_ref())?)
        };
        let version = target::version_of(self, &req).await;
        let launchable = target::Launchable {
            version,
            ..target::load_pipeline(self, &req)?
        };
        let project = project::resolve(self, &req, parent.as_ref()).await?;
        // Its Projet carries its Droits (ADR-0119).
        if req.no_repo && project.is_none() {
            return Err(target::bad_request(target::NO_REPO_WITHOUT_PROJECT));
        }
        let provisioning = match &target {
            Some(target) => freeze::provisioning(self, &req, target, project.as_deref()).await?,
            None => freeze::Provisioning::none(),
        };

        let run_id = generate_run_id();
        // Freeze the fork point NOW, from the same local `source_ref`
        // `create_worktree` will cut the run branch from, or a later HEAD move in
        // the shared checkout displaces the LOC/diff base and sweeps in phantom
        // line counts. A resolve failure is non-fatal — it degrades to the
        // `source_branch`/`HEAD` fallback ladder at read time and must never
        // block run creation.
        let fork_sha = target.as_ref().and_then(|target| {
            match self
                .runner()
                .rev_parse_verified(&target.run_repo_root, &target.source_ref)
            {
                Ok(sha) => Some(sha),
                Err(e) => {
                    warn!(
                        "could not resolve fork_sha for run {run_id} from {}: {e}",
                        target.source_ref
                    );
                    None
                }
            }
        });

        // The instance settings, read FRESH at the create chokepoint so a
        // `PUT /settings` bites on the next create with no restart (ADR-0015).
        let defaults = self.settings.defaults().await.unwrap_or_default();
        // CORE-383: where the Run's folders go, decided once here by the
        // Racine des Runs and frozen with it.
        let sandbox = freeze::sandbox(self, &req, defaults.default_sandbox.clone()).await?;
        no_sandbox::check(self.runners(), &run_id, &req, &sandbox.mode)?;
        // CORE-388: where the Run runs, asked once its target and sandbox are
        // resolved and before any of it exists: the Runner it is assigned to
        // makes its workspace.
        // API 0.46: a refused Run is not created (nothing of it exists yet);
        // a Run no Runner has a place for is created, and waits.
        let floor = self.floor_of_new(&sandbox.mode, sandbox.chosen);
        let new = NewRun {
            run_id: &run_id,
            repo: target.as_ref().map(|t| t.run_repo_root.as_path()),
            project: project.as_deref(),
            req: &req,
            pipeline: &launchable.pipeline,
            sandboxed: !sandbox.mode.is_off(),
        };
        let assigned = assign_new_run(self, new, &floor)
            .await
            .map_err(|refusal| crate::application::run_queue::refused(&run_id, &refusal))?;
        // On the embedded Runner, an extension may impose the Sandbox.
        let sandbox = match floor.raises().filter(|_| assigned.is_embedded()) {
            Some(imposed) => freeze::raised(self, imposed).await?,
            None => sandbox,
        };
        // CORE-441: a Run on a provided Runner is made on the daemon only, as
        // a waiting Run is; its Runner gets its workspace after the answer
        // (`preparation`). Until then, every operation on it stays here.
        let run_dir = target::run_dir(self, &defaults, target.as_ref(), &assigned, &run_id)?;
        let prepared_on = assigned.runner.clone();
        if prepared_on.is_some() {
            self.runners().record(&run_id, None);
        }
        let mut started = payload::run_started(
            self,
            payload::Frozen {
                req: &req,
                target: target.as_ref(),
                run_dir: &run_dir,
                launchable: &launchable,
                provisioning_rules: &provisioning.rules,
                sandbox: &sandbox,
                run_id: &run_id,
                fork_sha: fork_sha.as_deref(),
                defaults: &defaults,
                parent: parent.as_ref(),
                session: session.as_ref(),
                attachments: &attachments,
                project: project.as_deref(),
            },
        )
        .await;
        let worktree_dir = match materialize::materialize(
            self,
            &run_id,
            &mut started,
            materialize::Materials {
                target: target.as_ref(),
                run_dir: &run_dir,
                launchable: &launchable,
                provisioning_plan: &provisioning.plan,
                input: &req.input,
                attachments: &attachments,
            },
        )
        .await
        {
            Ok(dir) => dir,
            Err(refusal) => {
                // The provider is told, and frees the place it reserved.
                if prepared_on.is_some() {
                    self.runners().record(&run_id, prepared_on.clone());
                }
                if let Some(target) = &target {
                    crate::application::affectation::forget_assignment(
                        self,
                        &run_id,
                        &target.run_repo_root,
                    )
                    .await;
                }
                return Err(refusal);
            }
        };
        // The Run layer is stored once the Run exists, before any of its
        // sessions can launch: a refused creation leaves no secret behind.
        if !env.is_empty() {
            let saved = self.projects.save_run_env(&run_id, env).await;
            if let (Err(_), Some(runner), Some(target)) = (&saved, &prepared_on, &target) {
                // Never prepared: its Runner frees the place.
                self.runners().record(&run_id, Some(runner.clone()));
                let repo = &target.run_repo_root;
                crate::application::affectation::forget_assignment(self, &run_id, repo).await;
            }
            saved.map_err(|e| {
                tracing::error!("failed to store the variables of run {run_id}: {e}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    serde_json::json!({ "error": "variables store unavailable" }),
                )
            })?;
        }

        // Manager on demand: the automatic spawn is GATED on the instance
        // setting (`stored → env PDO_MANAGER_ENABLED → false`), read FRESH at the
        // edge like every instance knob. It is NOT a permission — the Manager
        // tab's manual start is always available, which is what keeps the
        // setting honest — and it applies to future Runs only: a live Run is
        // unaffected by a mid-flight toggle.
        // The extensions stamp the Run (each handed its value of `extensions`)
        // BEFORE its first Node is launched, on every path that launches one
        // (a gesture, a Trigger's fire, a retry): what they stamp is there
        // when the Node reads it. A Run nobody is known to have created (a
        // retry of a Run older than `created_by`) is stamped by nobody.
        if let Some(actor) = &req.created_by {
            self.stamp_run(actor, &run_id, &req.extensions).await;
        }

        let manager_enabled = self
            .settings
            .defaults()
            .await
            .is_some_and(|d| d.manager_enabled);
        // CORE-241: a pipeline nothing starts (Start wired to no node, no root,
        // no on-demand node) would leave the Run `running` for good with no
        // node live. It fails at once instead, saying why, and nothing is
        // started for it: no container, no node, no Manager.
        if let Some(reason) =
            pdo_pipeline::domain::pipeline::start_leads_nowhere(&launchable.pipeline)
        {
            // Nothing is prepared for it: its Runner frees the place.
            if let (Some(runner), Some(target)) = (&prepared_on, &target) {
                self.runners().record(&run_id, Some(runner.clone()));
                crate::application::affectation::forget_assignment(
                    self,
                    &run_id,
                    &target.run_repo_root,
                )
                .await;
            }
            emit_run_event(
                self,
                &run_id,
                EventKind::RunFailed,
                Some(serde_json::json!({ "reason": reason })),
            )
            .await;
        } else if assigned.waits {
            // API 0.46: nothing starts; the walk of the waiting Runs does.
            emit_run_event(self, &run_id, EventKind::RunWaitingForRunner, None).await;
            info!("Run {run_id} waits for a Runner");
            // A place freed while it was made would have found it not waiting yet.
            let runs = self.clone();
            tokio::spawn(async move { runs.walk_waiting_runs().await });
            return Ok(run_id);
        } else if let Some(runner) = prepared_on {
            // CORE-441: the creation answers now; the Runner clones it, then
            // its first node starts, or it fails with the cause of the clone.
            let name = assigned.name.clone().unwrap_or_else(|| runner.to_string());
            self.begin_preparation(&run_id, runner, name).await;
            return Ok(run_id);
        } else {
            launch::launch(
                self,
                &run_id,
                &worktree_dir,
                !sandbox.mode.is_off(),
                started.name_hint,
                manager_enabled,
            )
            .await;
        }

        info!(
            "Run {run_id} started for pipeline {}",
            launchable.pipeline.name
        );
        Ok(run_id)
    }
}
