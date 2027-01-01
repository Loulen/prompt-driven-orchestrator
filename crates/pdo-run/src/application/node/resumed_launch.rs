//! What a resumed session is launched with: asked by [`reattach`](super::reattach),
//! or before it by a resume on another Runner (CORE-528).

use pdo_runner::domain::contract::HostedLaunch;

use crate::application::node::extension_launch::{hosted_contribution, session_ref_of};
use crate::application::session_run::book::place_of;
use crate::domain::state;
use crate::Runs;

/// What a resumed session is launched with (API 0.8, CORE-382): what the
/// extensions give its launch, then the declared variables it receives.
pub struct ResumedLaunch {
    pub env: pdo_kernel::extension_host::NodeContribution,
    /// The declared variables the session receives (to freeze).
    pub declared: Vec<pdo_workspace::domain::declared_env::ResolvedVar>,
}

impl ResumedLaunch {
    /// The `projects/` root of the `CLAUDE_CONFIG_DIR` the session is given,
    /// `None` for the store's own: where it reads its conversation.
    pub fn claude_root(&self) -> Option<std::path::PathBuf> {
        self.env
            .env
            .get(crate::application::node::extension_launch::CLAUDE_CONFIG_DIR)
            .filter(|dir| !dir.trim().is_empty())
            .map(|dir| std::path::PathBuf::from(dir).join("projects"))
    }

    /// The `claude_config_dir` of a new Tentative's `NodeStarted`, frozen as a
    /// launch freezes it: the one its session is given now, none when it is
    /// given none or when it is a declared secret (never the one of the Runner
    /// it left).
    pub(super) fn freeze_config_dir(
        &self,
        fields: &mut serde_json::Map<String, serde_json::Value>,
    ) {
        use crate::application::node::extension_launch::CLAUDE_CONFIG_DIR;
        let secret = self
            .declared
            .iter()
            .any(|var| var.secret && var.name == CLAUDE_CONFIG_DIR);
        match self.env.env.get(CLAUDE_CONFIG_DIR) {
            Some(dir) if !secret => {
                fields.insert("claude_config_dir".into(), dir.clone().into());
            }
            _ => {
                fields.remove("claude_config_dir");
            }
        }
    }
}

/// Variables of a session's launch, as `(name, value)`.
type Vars<'a> = &'a [(String, String)];

/// What the resumed session of `(node_id, iter)`, working in `working_dir`,
/// is launched with: the extensions' contribution, then the declared
/// variables as they stand now, but those its harness (`harness_env`) or its
/// sandbox (`set_env`) set.
pub(crate) async fn resumed_launch(
    state: &Runs,
    run_state: &state::RunState,
    (node_id, iter): (&str, i64),
    (working_dir, repo_root): (&std::path::Path, &std::path::Path),
    (harness_env, set_env): (Vars<'_>, Vars<'_>),
) -> ResumedLaunch {
    use crate::application::node::declared_env::{apply, session_names, DeclaredLayers};
    if let Some(session) = &run_state.session {
        // The agent of a session is given no declared variable.
        return ResumedLaunch {
            env: hosted_contribution(state, run_state, session, working_dir),
            declared: Vec::new(),
        };
    }
    let mut env = crate::application::node::extension_launch::contribution(
        state,
        run_state,
        node_id,
        iter,
        pdo_extension_api::NodeKind::Agent,
    )
    .await;
    let pipeline_path = crate::application::paths::resolve_run_pipeline_path(state, run_state);
    let layers = DeclaredLayers::read(state, run_state, node_id, &pipeline_path).await;
    let resolved = layers.resolve(&run_state.run_id, node_id, iter, working_dir, repo_root);
    let taken = session_names(Some(harness_env), false, set_env);
    let declared = apply(&mut env, &resolved, run_state, &taken);
    ResumedLaunch { env, declared }
}

/// How the agent of the session `run` executes goes back into its
/// conversation; `None` for a node's.
pub(super) fn hosted_again(state: &Runs, run: &state::RunState) -> Option<HostedLaunch> {
    let place = place_of(&state.repo_root, run)?;
    Some(HostedLaunch {
        files_in: crate::application::paths::run_worktree(state, run),
        live_dir: place.live_dir,
        resume: true,
    })
}

/// Tell the extensions the session `session_name` of `run` started again
/// (CORE-61), by the Run's creator, or by who started the session it executes.
pub(super) fn tell_started(state: &Runs, run: &state::RunState, session_name: &str) {
    match &run.session {
        Some(session) => state.sessions().started(
            session_ref_of(&run.run_id, &session.extension, &session.open.key),
            session.starter.clone(),
        ),
        None => state
            .sessions()
            .started_named(session_name, run.created_by.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::ResumedLaunch;

    #[test]
    fn a_new_tentative_records_the_config_dir_its_session_is_given_now() {
        use pdo_kernel::extension_host::NodeContribution;
        let dir = crate::application::node::extension_launch::CLAUDE_CONFIG_DIR;
        let mut fields = serde_json::Map::new();
        fields.insert("claude_config_dir".into(), "/runner-a/profile".into());
        let mut env = NodeContribution::default();
        env.env
            .insert(dir.to_string(), "/daemon/profile".to_string());
        let launch = ResumedLaunch {
            env,
            declared: Vec::new(),
        };
        assert_eq!(
            launch.claude_root(),
            Some(std::path::PathBuf::from("/daemon/profile/projects"))
        );
        launch.freeze_config_dir(&mut fields);
        assert_eq!(fields["claude_config_dir"], "/daemon/profile");
        let none = ResumedLaunch {
            env: NodeContribution::default(),
            declared: Vec::new(),
        };
        assert_eq!(none.claude_root(), None);
        none.freeze_config_dir(&mut fields);
        assert!(!fields.contains_key("claude_config_dir"));
    }
}
