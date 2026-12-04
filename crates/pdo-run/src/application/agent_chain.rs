//! The coarse tiers of the agentic-profile chain (ADR-0057, amended by ADR-0118): the Projet, the Défaut d'un Acteur, the
//! instance and its legacy defaults, and the profiles snapshot — read fresh,
//! each degrading to transparent on a store error, so a lookup never fails a
//! spawn. A node's spawn lays its Node and Run tiers over them; a Session
//! hébergée resolves on them alone.

use std::collections::BTreeMap;

use pdo_harness::agent_choice::{self, AgentChoice, ResolvedCombo};
use pdo_kernel::Actor;
use tracing::warn;

use crate::application::settings::{stored_default_harness, stored_default_harness_models};
use crate::domain::state::RunState;
use crate::Runs;

/// The Actor whose Défaut applies to a Run: the Dernier éditeur of the
/// Trigger that fired it, else its Créateur. `None` on a Run older than
/// either was recorded.
pub fn author_of(run: &RunState) -> Option<&Actor> {
    run.trigger_editor.as_ref().or(run.created_by.as_ref())
}

/// The Projet, Acteur and instance tiers, and the one profiles snapshot every
/// reference of a resolution is looked up in (ADR-0057 ¶4).
pub struct CoarseTiers {
    pub project_choice: Option<AgentChoice>,
    pub project_harness: Option<String>,
    pub actor_choice: Option<AgentChoice>,
    pub instance_choice: Option<AgentChoice>,
    pub instance_default_harness: Option<String>,
    pub instance_default_models: BTreeMap<String, String>,
    pub profiles: BTreeMap<String, ResolvedCombo>,
}

impl CoarseTiers {
    /// Read them for a resolution in `project` on behalf of `actor`.
    pub async fn read(runs: &Runs, project: Option<&str>, actor: Option<&Actor>) -> Self {
        use crate::application::node::project_tiers;
        let project_harness = project_tiers::project_harness(runs, project)
            .await
            .unwrap_or_else(|e| {
                warn!("project harness lookup failed for {project:?}: {e}");
                None
            });
        let project_choice = project_tiers::project_agent_choice(runs, project)
            .await
            .unwrap_or_else(|e| {
                warn!("project agent_choice lookup failed for {project:?}: {e}");
                None
            });
        let actor_choice = match actor {
            Some(actor) => runs
                .settings
                .actor_default(actor)
                .await
                .map(|profile_id| AgentChoice::Profile { profile_id }),
            None => None,
        };
        let instance_choice = runs.settings.defaults().await.and_then(|c| c.agent_choice);
        Self {
            project_choice,
            project_harness,
            actor_choice,
            instance_choice,
            instance_default_harness: stored_default_harness(runs).await,
            instance_default_models: stored_default_harness_models(runs).await,
            profiles: runs.settings.agent_profiles().await,
        }
    }

    /// The tiers below `node` and `run`, as the resolver reads them.
    pub fn tiers<'a>(&'a self) -> agent_choice::Tiers<'a> {
        agent_choice::Tiers {
            project_choice: self.project_choice.as_ref(),
            project_harness: self.project_harness.as_deref(),
            actor_choice: self.actor_choice.as_ref(),
            instance_choice: self.instance_choice.as_ref(),
            instance_default_harness: self.instance_default_harness.as_deref(),
            instance_default_models: Some(&self.instance_default_models),
            ..Default::default()
        }
    }

    /// Resolve with `tiers`, built over [`CoarseTiers::tiers`].
    pub fn resolve(&self, tiers: &agent_choice::Tiers<'_>) -> agent_choice::Resolved {
        agent_choice::resolve(tiers, &self.profiles, agent_choice::DEFAULT_PROFILE_ID)
    }
}

/// The combination of a session outside any Run (a Session hébergée): the
/// Projet it works in, then the Défaut of the Actor who opens it, then the
/// instance — harness, model and effort from the first explicit tier.
pub async fn resolve_outside_run(
    runs: &Runs,
    project: Option<&str>,
    actor: Option<&Actor>,
) -> agent_choice::Resolved {
    let coarse = CoarseTiers::read(runs, project, actor).await;
    coarse.resolve(&coarse.tiers())
}

/// The harness a Run runs on (CORE-432), node tiers aside: its own Agent,
/// else the Projet's, the Défaut of its author, the instance's — as a free
/// node of the Run resolves it. What its Affectation is asked with.
pub async fn run_harness(
    runs: &Runs,
    project: Option<&str>,
    author: Option<&Actor>,
    choice: Option<&AgentChoice>,
    harness: Option<&str>,
) -> String {
    let coarse = CoarseTiers::read(runs, project, author).await;
    let tiers = agent_choice::Tiers {
        run_choice: choice,
        run_harness: harness.map(str::trim),
        ..coarse.tiers()
    };
    coarse.resolve(&tiers).combo.harness
}

/// [`run_harness`] of a Run already created, from what its `RunStarted` froze.
pub async fn run_harness_of(runs: &Runs, run: &RunState) -> String {
    run_harness(
        runs,
        run.project_id.as_deref(),
        author_of(run),
        run.agent_choice.as_ref(),
        run.harness.as_deref(),
    )
    .await
}
