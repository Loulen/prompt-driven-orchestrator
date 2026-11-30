//! The declared variables of a Node's session (CORE-382, ADR draft « les
//! variables d'environnement déclarées »): the four layers read **fresh** at
//! each launch (instance, Projet, Run from the workspace store, the Node's
//! `env` from the pipeline the Run launches), merged by name, their tokens
//! replaced, then added to what the session's launch file exports — never to
//! a command line (ADR-0098). A change made after a launch only reaches the
//! sessions launched after it (*Visibilité au spawn*).

use std::path::Path;

use pdo_kernel::extension_host::NodeContribution;
use pdo_workspace::domain::declared_env::{
    self, DeclaredVar, EnvLayer, EnvOwner, ResolvedVar, Tokens,
};
use pdo_workspace::domain::worktree_layout::worktree_dir_for_run;
use tracing::warn;

use crate::domain::event;
use crate::domain::state::RunState;
use crate::Runs;

/// The four layers of a Node's session, as stored: tokens not yet replaced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeclaredLayers {
    pub instance: Vec<DeclaredVar>,
    pub project: Vec<DeclaredVar>,
    pub run: Vec<DeclaredVar>,
    pub node: Vec<DeclaredVar>,
}

impl DeclaredLayers {
    /// Read the layers of `node_id` in `run`, its own read in the pipeline at
    /// `pipeline_path`. A store that cannot answer leaves its layer empty, with
    /// a warning: a launch never fails on it.
    ///
    /// Boxed: a spawn can run inside a completion's request, whose stack the
    /// reads' state must not weigh on.
    pub async fn read(runs: &Runs, run: &RunState, node_id: &str, pipeline_path: &Path) -> Self {
        Box::pin(Self::read_layers(runs, run, node_id, pipeline_path)).await
    }

    async fn read_layers(runs: &Runs, run: &RunState, node_id: &str, pipeline_path: &Path) -> Self {
        let read = |owner: EnvOwner| async move {
            runs.projects
                .declared_env(&owner)
                .await
                .unwrap_or_else(|e| {
                    warn!(
                        "run {}: the declared variables of {owner:?} are unreadable: {e}",
                        run.run_id
                    );
                    Vec::new()
                })
        };
        let project = match &run.project_id {
            Some(id) => read(EnvOwner::Project(id.clone())).await,
            None => Vec::new(),
        };
        let node = std::fs::read_to_string(pipeline_path)
            .map(|yaml| pdo_pipeline::domain::pipeline::node_env_in(&yaml, node_id))
            .unwrap_or_default();
        Self {
            instance: read(EnvOwner::Instance).await,
            project,
            run: read(EnvOwner::Run(run.run_id.clone())).await,
            node: declared_env::node_layer(&node),
        }
    }

    /// The variables the session of iteration `iter` of `node_id` receives,
    /// working in `worktree`, of the Run whose primary repository is `repo`.
    pub fn resolve(
        &self,
        run_id: &str,
        node_id: &str,
        iter: i64,
        worktree: &Path,
        repo: &Path,
    ) -> Vec<ResolvedVar> {
        let run_dir = worktree_dir_for_run(repo, run_id)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let tokens = Tokens {
            run_id: run_id.to_string(),
            node_id: node_id.to_string(),
            iter,
            run_dir: run_dir.to_string_lossy().into_owned(),
            worktree: worktree.to_string_lossy().into_owned(),
            repo: repo.to_string_lossy().into_owned(),
        };
        declared_env::resolve(
            &[
                (EnvLayer::Instance, &self.instance),
                (EnvLayer::Project, &self.project),
                (EnvLayer::Run, &self.run),
                (EnvLayer::Node, &self.node),
            ],
            &tokens,
        )
    }
}

/// The pipeline a session of `run` launches from: the Run's own copy, else
/// the shared pipeline it names.
pub fn pipeline_path_of(repo_root: &Path, run: &RunState) -> std::path::PathBuf {
    use crate::application::paths::{resolve_pipeline_path, run_scoped_pipeline_path};
    let run_scoped = run_scoped_pipeline_path(repo_root, &run.run_id);
    if run_scoped.exists() {
        run_scoped
    } else {
        resolve_pipeline_path(repo_root, &run.pipeline_name)
    }
}

/// The names the session's launch sets itself besides the core's, which a
/// declared variable never overwrites: the harness's `env` (an agent), the
/// variables forced on a script, the staging set's `set_env` (a sandbox).
pub fn session_names(
    harness_env: Option<&[(String, String)]>,
    is_script: bool,
    set_env: &[(String, String)],
) -> Vec<String> {
    let forced = if is_script {
        pdo_session::domain::launch::forced_ccr_env()
    } else {
        Vec::new()
    };
    harness_env
        .unwrap_or_default()
        .iter()
        .chain(forced.iter())
        .chain(set_env.iter())
        .map(|(name, _)| name.clone())
        .collect()
}

/// Add `resolved` to the variables the session's launch exports, over those of
/// the extensions: a declared variable is the operator's most specific choice.
/// A name `run`'s sandbox profile sets, or one of `taken` ([`session_names`]),
/// stays the launch's own; the core's (`PDO_*`, `PATH`, `HOME`) were refused at
/// every write. Hands back what the session really receives, to freeze.
pub fn apply(
    contribution: &mut NodeContribution,
    resolved: &[ResolvedVar],
    run: &RunState,
    taken: &[String],
) -> Vec<ResolvedVar> {
    let mut received = Vec::with_capacity(resolved.len());
    for var in resolved {
        let sandbox_sets = run
            .sandbox_env
            .as_ref()
            .is_some_and(|env| env.contains_key(&var.name));
        if sandbox_sets || taken.contains(&var.name) {
            warn!(
                "the declared variable `{}` is set by the session's launch: not overwritten",
                var.name
            );
            continue;
        }
        contribution
            .env
            .insert(var.name.clone(), var.value.clone().unwrap_or_default());
        received.push(var.clone());
    }
    received
}

/// FREEZE on the `NodeStarted` the variables the session received, each
/// secret without its value: what the inspector shows « at spawn ». Written
/// only when there are some, so every other `NodeStarted` keeps its shape.
///
/// A secret declared under a name the core reads back from the launch's
/// environment (`CLAUDE_CONFIG_DIR`, the git identity) takes back what
/// `freeze_extension_env` froze from it: no secret value reaches the log.
pub fn freeze(node_started: &mut event::Event, resolved: &[ResolvedVar]) {
    use crate::application::node::extension_launch::CLAUDE_CONFIG_DIR;
    use pdo_workspace::domain::commit_identity::GIT_IDENTITY_VARS;
    if resolved.is_empty() {
        return;
    }
    let Some(payload) = node_started.payload.as_mut() else {
        return;
    };
    payload["declared_env"] = serde_json::json!(declared_env::masked_resolved(resolved));
    let Some(object) = payload.as_object_mut() else {
        return;
    };
    for var in resolved.iter().filter(|var| var.secret) {
        if var.name == CLAUDE_CONFIG_DIR {
            object.remove("claude_config_dir");
        }
        if GIT_IDENTITY_VARS.contains(&var.name.as_str()) {
            object.remove("git_identity");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layers() -> DeclaredLayers {
        DeclaredLayers {
            instance: vec![
                DeclaredVar::plain("GREETING", "instance"),
                DeclaredVar::plain("SANDBOXED", "x"),
            ],
            project: vec![
                DeclaredVar::plain("GREETING", "projet-{run_id}"),
                DeclaredVar::secret("TOKEN", "s3cr3t"),
            ],
            run: vec![],
            node: vec![DeclaredVar::plain("TARGET", "{worktree}/target")],
        }
    }

    #[test]
    fn the_layers_resolve_with_the_tokens_of_the_session() {
        let resolved = layers().resolve(
            "r1",
            "build",
            1,
            Path::new("/repo/.pdo/runs/r1/worktree-build"),
            Path::new("/repo"),
        );
        let get = |name: &str| resolved.iter().find(|v| v.name == name).unwrap();
        assert_eq!(get("GREETING").value.as_deref(), Some("projet-r1"));
        assert_eq!(get("GREETING").layer, EnvLayer::Project);
        assert_eq!(
            get("TARGET").value.as_deref(),
            Some("/repo/.pdo/runs/r1/worktree-build/target")
        );
        let mut run = layers();
        run.run = vec![DeclaredVar::plain("RUN_DIR", "{run_dir}")];
        let resolved = run.resolve("r1", "n", 0, Path::new("/w"), Path::new("/repo"));
        let dir = resolved.iter().find(|v| v.name == "RUN_DIR").unwrap();
        assert_eq!(dir.value.as_deref(), Some("/repo/.pdo/runs/r1"));
    }

    #[test]
    fn the_session_receives_the_secret_and_the_log_never_does() {
        let resolved = layers().resolve("r1", "n", 0, Path::new("/w"), Path::new("/repo"));
        let started_run = event::Event {
            id: None,
            run_id: "r1".into(),
            ts: String::new(),
            kind: event::EventKind::RunStarted,
            node_id: None,
            iter: None,
            payload: Some(serde_json::json!({ "pipeline_name": "p" })),
        };
        let mut run = crate::domain::projection::project(&[started_run]).unwrap();
        run.sandbox_env = Some([("SANDBOXED".to_string(), "sbx".to_string())].into());
        let mut contribution = NodeContribution::default();
        contribution
            .env
            .insert("GREETING".into(), "from-an-extension".into());
        let harness_env = [("HARNESS_OWN".to_string(), "1".to_string())];
        assert!(session_names(Some(&harness_env), false, &[]).contains(&"HARNESS_OWN".to_string()));
        let taken = session_names(None, true, &[]);
        let received = apply(&mut contribution, &resolved, &run, &taken);
        assert_eq!(contribution.env["TOKEN"], "s3cr3t");
        assert!(received.iter().all(|v| v.name != "SANDBOXED"));
        assert_eq!(
            contribution.env["GREETING"], "projet-r1",
            "declared beats extension"
        );
        assert!(
            !contribution.env.contains_key("SANDBOXED"),
            "the sandbox's stays"
        );

        let mut started = event::Event {
            id: None,
            run_id: "r1".into(),
            ts: String::new(),
            kind: event::EventKind::NodeStarted,
            node_id: Some("n".into()),
            iter: Some(0),
            payload: Some(serde_json::json!({})),
        };
        freeze(&mut started, &resolved);
        let frozen = started.payload.unwrap()["declared_env"].to_string();
        assert!(
            frozen.contains("TOKEN") && !frozen.contains("s3cr3t"),
            "{frozen}"
        );
    }
}
