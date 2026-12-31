//! What the extensions contribute to the launch of a Node (API 0.8) and of the
//! Run's Pipeline Manager (API 0.13): the variables added to its environment
//! and the text placed at the top of its prompt, asked once per launch with who
//! starts the session, who created the Run and in which Projet. The core adds
//! the instance's Public URL (`PDO_PUBLIC_URL`), always set, read fresh at
//! every launch, and to a Node the branches its Run started from
//! (`PDO_SOURCE_BRANCH`, `PDO_SECONDARY_BASE_BRANCHES`).

use pdo_extension_api::{
    Actor, NodeKind, NodeLaunch, SessionKind, SessionLaunch, SessionRef, TriggerProvenance,
    RUN_PRIVATE_DIR,
};
use pdo_kernel::extension_host::NodeContribution;
use pdo_kernel::public_url::PUBLIC_URL_ENV;
use pdo_runner::domain::contract::private_dir;
use pdo_session::domain::names::{
    manager_session_name, node_session_name, session_run_session_name,
};

use crate::application::paths::effective_repo_root;
use crate::domain::session_run::SessionRun;
use crate::domain::state::RunState;
use crate::Runs;

pub use pdo_kernel::extension_host::CLAUDE_CONFIG_DIR;

/// What the extensions add to the launch of iteration `iter` of `node_id`, a
/// `kind` Node of `run`, started by the Run's creator. The variables the Run's
/// sandbox profile sets are the core's: they are dropped here (the session
/// drops the others it sets).
pub async fn contribution(
    runs: &Runs,
    run: &RunState,
    node_id: &str,
    iter: i64,
    kind: NodeKind,
) -> NodeContribution {
    let launch = session_launch(runs, run, node_id, iter, kind).await;
    let mut contribution = without_sandbox_names(runs.extensions().session_launch(&launch), run);
    mark_private_dir(&mut contribution);
    with_run_branches(&mut contribution, run);
    with_public_url(contribution, runs).await
}

/// The Run's Dossier privé, where an extension's value names it
/// ([`RUN_PRIVATE_DIR`]): marked for the Runner that launches the session,
/// which alone knows its path. Never in [`CLAUDE_CONFIG_DIR`], which the core
/// reads the transcripts under: dropped with a warning.
fn mark_private_dir(contribution: &mut NodeContribution) {
    contribution.env.retain(|name, value| {
        let unreadable = name == CLAUDE_CONFIG_DIR && value.contains(RUN_PRIVATE_DIR);
        if unreadable {
            tracing::warn!(
                "an extension's variable `{name}` names the Run's private folder, where the \
                 core cannot read its transcripts: dropped"
            );
        }
        !unreadable
    });
    for value in contribution.env.values_mut() {
        if value.contains(RUN_PRIVATE_DIR) {
            *value = value.replace(RUN_PRIVATE_DIR, private_dir::RUN_PRIVATE_DIR);
        }
    }
}

/// The branches `run` started from (CORE-616), which no extension sets: an
/// extension's variable of the same name is dropped with a warning, even when
/// the Run has no value for it.
fn with_run_branches(contribution: &mut NodeContribution, run: &RunState) {
    use crate::domain::run_branches::{branch_env, SECONDARY_BASE_BRANCHES_ENV, SOURCE_BRANCH_ENV};
    for name in [SOURCE_BRANCH_ENV, SECONDARY_BASE_BRANCHES_ENV] {
        if contribution.env.remove(name).is_some() {
            tracing::warn!("an extension's variable `{name}` is the core's: not overwritten");
        }
    }
    contribution.env.extend(branch_env(run));
}

/// The branche source a Node's launch carries (`PDO_SOURCE_BRANCH`), the one
/// value its preamble names.
pub fn source_branch(contribution: &NodeContribution) -> Option<&str> {
    contribution
        .env
        .get(crate::domain::run_branches::SOURCE_BRANCH_ENV)
        .map(String::as_str)
}

/// `contribution` with the instance's Public URL, which no extension
/// overrides. A launch whose Run cannot be read gets it too, on an empty
/// contribution: every session receives the Public URL.
pub(crate) async fn with_public_url(
    mut contribution: NodeContribution,
    runs: &Runs,
) -> NodeContribution {
    let url = crate::application::settings::public_url(runs).await;
    contribution.env.insert(PUBLIC_URL_ENV.to_string(), url);
    contribution
}

/// What the extensions add to the launch of `run`'s Pipeline Manager, started
/// by `started_by` (API 0.13).
pub async fn manager_contribution(
    runs: &Runs,
    run: &RunState,
    started_by: Option<Actor>,
) -> NodeContribution {
    let (_, project) = repository_and_project(runs, run).await;
    let mut launch = SessionLaunch::new(
        SessionRef::new(manager_session_name(&run.run_id), SessionKind::Manager)
            .in_run(&run.run_id),
    )
    .in_projects(project);
    if let Some(actor) = started_by {
        launch = launch.started_by(actor);
    }
    let mut contribution = without_sandbox_names(runs.extensions().session_launch(&launch), run);
    mark_private_dir(&mut contribution);
    with_public_url(contribution, runs).await
}

/// The session of the Run `run_id`, as the extensions see it.
pub(crate) fn session_ref_of(run_id: &str, extension: &str, key: &str) -> SessionRef {
    SessionRef::new(session_run_session_name(run_id), SessionKind::Hosted).hosted_by(extension, key)
}

/// What the extensions add to the launch of `session`, which `run` executes in
/// `cwd`, started by its last starter.
pub(crate) fn hosted_contribution(
    runs: &Runs,
    run: &RunState,
    session: &SessionRun,
    cwd: &std::path::Path,
) -> NodeContribution {
    let mut launch = SessionLaunch::new(session_ref_of(
        &run.run_id,
        &session.extension,
        &session.open.key,
    ))
    .in_projects(session.open.project.clone())
    .in_dir(cwd.to_string_lossy());
    if let Some(actor) = &session.starter {
        launch = launch.started_by(actor.clone());
    }
    let mut contribution = without_sandbox_names(runs.extensions().session_launch(&launch), run);
    mark_private_dir(&mut contribution);
    contribution
}

/// The launch of a Node's session as the extensions see it: the Node's
/// launch, started by the Run's creator, in the Projet of its repository.
pub async fn session_launch(
    runs: &Runs,
    run: &RunState,
    node_id: &str,
    iter: i64,
    kind: NodeKind,
) -> SessionLaunch {
    let node = node_launch(runs, run, node_id, iter, kind).await;
    let mut launch = SessionLaunch::new(
        SessionRef::new(
            node_session_name(&run.run_id, node_id, iter),
            SessionKind::Node,
        )
        .in_run(&run.run_id)
        .of_node(node_id, iter),
    )
    .in_projects(node.project.clone());
    if let Some(actor) = &run.created_by {
        launch = launch.started_by(actor.clone());
    }
    launch.of_node(node)
}

/// `contribution` without the variables `run`'s sandbox profile sets.
fn without_sandbox_names(mut contribution: NodeContribution, run: &RunState) -> NodeContribution {
    if let Some(profile_env) = &run.sandbox_env {
        contribution.env.retain(|name, _| {
            let taken = profile_env.contains_key(name);
            if taken {
                tracing::warn!(
                    "an extension's variable `{name}` is the sandbox's: not overwritten"
                );
            }
            !taken
        });
    }
    contribution
}

/// The launch as the extensions see it.
pub async fn node_launch(
    runs: &Runs,
    run: &RunState,
    node_id: &str,
    iter: i64,
    kind: NodeKind,
) -> NodeLaunch {
    let (repository, project) = repository_and_project(runs, run).await;
    let mut launch = NodeLaunch::new(&run.run_id, node_id, iter, kind, repository);
    if let Some(actor) = &run.created_by {
        launch = launch.created_by(actor.clone());
    }
    if let Some(trigger_id) = &run.triggered_by {
        launch = launch.fired_by(TriggerProvenance::new(
            trigger_id,
            run.trigger_editor.clone(),
        ));
    }
    if let Some(project) = project {
        launch = launch.in_project(project);
    }
    launch
}

/// The Run's primary repository, and the Projet recorded on it (ADR-0087).
async fn repository_and_project(runs: &Runs, run: &RunState) -> (String, Option<String>) {
    let repository = effective_repo_root(runs, run)
        .to_string_lossy()
        .into_owned();
    (repository, run.project_id.clone())
}

/// The kind of a pipeline node, as the launch hooks name it.
pub fn node_kind(node_type: &pdo_pipeline::domain::pipeline::NodeType) -> NodeKind {
    if *node_type == pdo_pipeline::domain::pipeline::NodeType::Script {
        NodeKind::Script
    } else {
        NodeKind::Agent
    }
}

/// The variables as the session takes them, in name order.
pub fn env_pairs(contribution: &NodeContribution) -> Vec<(String, String)> {
    contribution
        .env
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// FREEZE on the `NodeStarted` what the core reads back from the environment
/// the extensions gave the node. Each key is written only when given, so every
/// other `NodeStarted` keeps its shape.
///
/// - API 0.8: the `CLAUDE_CONFIG_DIR`, so its cost and liveness read its
///   transcripts under that folder.
/// - CORE-43: the git identity (`GIT_AUTHOR_*` / `GIT_COMMITTER_*`), which signs
///   its delivery. Nothing else of that environment: it may carry secrets, and
///   the event log is read by every Reader of the Run.
pub(crate) fn freeze_extension_env(
    node_started: &mut crate::domain::event::Event,
    extension: &pdo_kernel::extension_host::NodeContribution,
) {
    let Some(payload) = node_started.payload.as_mut() else {
        return;
    };
    if let Some(dir) = extension.env.get(CLAUDE_CONFIG_DIR) {
        payload["claude_config_dir"] = serde_json::json!(dir);
    }
    let identity = pdo_workspace::domain::commit_identity::CommitIdentity::from_env(&extension.env);
    if !identity.is_empty() {
        payload["git_identity"] = serde_json::json!(identity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut contribution = NodeContribution::default();
        for (name, value) in pairs {
            contribution.env.insert(name.to_string(), value.to_string());
        }
        mark_private_dir(&mut contribution);
        env_pairs(&contribution)
    }

    #[test]
    fn the_private_folder_an_extension_names_is_marked_for_the_runner() {
        assert_eq!(
            marked(&[
                ("ALONE", "{run_private_dir}"),
                (
                    "IN_A_PATH",
                    "{run_private_dir}/tool:{run_private_dir}/other"
                ),
                ("PLAIN", "{run_id}/x"),
            ]),
            [
                ("ALONE", "@@PDO_RUN_PRIVATE_DIR@@"),
                (
                    "IN_A_PATH",
                    "@@PDO_RUN_PRIVATE_DIR@@/tool:@@PDO_RUN_PRIVATE_DIR@@/other"
                ),
                ("PLAIN", "{run_id}/x"),
            ]
            .map(|(name, value)| (name.to_string(), value.to_string()))
        );
    }

    #[test]
    fn a_claude_config_dir_in_the_private_folder_is_dropped_any_other_stays() {
        assert!(marked(&[(CLAUDE_CONFIG_DIR, "{run_private_dir}/claude")]).is_empty());
        assert_eq!(marked(&[(CLAUDE_CONFIG_DIR, "/home/u/.claude-a")]).len(), 1);
    }
}
