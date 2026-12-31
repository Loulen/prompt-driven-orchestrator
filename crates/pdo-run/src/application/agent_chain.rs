//! The coarse tiers of the agentic-profile chain (ADR-0057, amended by ADR-0118): the Projet, the Défaut d'un Acteur, the
//! instance and its legacy defaults, and the profiles snapshot — read fresh,
//! each degrading to transparent on a store error, so a lookup never fails a
//! spawn. A node's spawn lays its Node and Run tiers over them; a Session
//! hébergée resolves on them alone.

use std::collections::BTreeMap;

use pdo_extension_api::{AssignmentRequest, NodeModel, PipelineHarnesses, PipelineNode};
use pdo_harness::agent_choice::{self, AgentChoice, ResolvedCombo};
use pdo_kernel::Actor;
use pdo_pipeline::domain::pipeline::{NodeDef, NodeType, PipelineDef};
use tracing::warn;

use crate::application::settings::{stored_default_harness, stored_default_harness_models};
use crate::domain::state::RunState;
use crate::Runs;

/// The Actor whose Défaut applies to a Run: whoever started the session it
/// executes last, else the Dernier éditeur of the Trigger that fired it, else
/// its Créateur. `None` on a Run older than
/// either was recorded.
pub fn author_of(run: &RunState) -> Option<&Actor> {
    let starter = run.session.as_ref().and_then(|s| s.starter.as_ref());
    starter
        .or(run.trigger_editor.as_ref())
        .or(run.created_by.as_ref())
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

/// The harnesses a Run can launch, as its Affectation is asked with them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunHarnesses {
    /// The harness it runs on (CORE-432), node tiers aside: its own Agent,
    /// else the Projet's, the Défaut of its author, the instance's — as a
    /// free node of the Run resolves it.
    pub harness: String,
    /// Each other harness an agent node of its pipeline resolves to over the
    /// same tiers (its own Agent, the harness it pins, CORE-444), in name
    /// order, with the nodes that run on it, in pipeline order (API 0.51).
    pub nodes: BTreeMap<String, Vec<PipelineNode>>,
    /// The harness and the model of every agent node, in pipeline order, the
    /// nodes on the Run's own harness included (API 0.53).
    pub node_models: Vec<NodeModel>,
}

impl RunHarnesses {
    /// Every harness its nodes can launch: [`Self::harness`] first, then
    /// each other one, once each, in name order.
    pub fn all(&self) -> Vec<String> {
        std::iter::once(self.harness.clone())
            .chain(self.nodes.keys().cloned())
            .collect()
    }

    /// `request`, asked with these harnesses.
    pub fn asked_in(self, request: AssignmentRequest) -> AssignmentRequest {
        let all = self.all();
        request
            .on_harness(self.harness)
            .launching(all)
            .with_harness_nodes(self.nodes)
            .with_node_models(self.node_models)
    }

    /// These harnesses, as an extension previews them (API 0.51).
    pub fn previewed(self) -> PipelineHarnesses {
        let mut preview = PipelineHarnesses::new(self.harness);
        for (harness, nodes) in self.nodes {
            for node in nodes {
                preview = preview.with_node_on(harness.clone(), node);
            }
        }
        for node_model in self.node_models {
            preview = preview.with_node_model(node_model);
        }
        preview
    }
}

/// A node of `pipeline` as people name it: its id, and its name when it has
/// one that is not blank.
fn pipeline_node(node: &NodeDef) -> PipelineNode {
    let named = PipelineNode::new(node.id.clone());
    match node.name.trim() {
        "" => named,
        name => named.named(name),
    }
}

/// The [`RunHarnesses`] of a Run in `project`, started by `author` with its
/// own `choice` or `harness`, running `pipeline`.
pub async fn run_harnesses(
    runs: &Runs,
    project: Option<&str>,
    author: Option<&Actor>,
    choice: Option<&AgentChoice>,
    harness: Option<&str>,
    pipeline: Option<&PipelineDef>,
) -> RunHarnesses {
    let coarse = CoarseTiers::read(runs, project, author).await;
    let run_tiers = agent_choice::Tiers {
        run_choice: choice,
        run_harness: harness.map(str::trim),
        ..coarse.tiers()
    };
    let harness = coarse.resolve(&run_tiers).combo.harness;
    let mut nodes: BTreeMap<String, Vec<PipelineNode>> = BTreeMap::new();
    let mut node_models = Vec::new();
    for node in pipeline
        .map(|pipeline| pipeline.nodes.as_slice())
        .unwrap_or_default()
        .iter()
        .filter(|node| node.node_type == NodeType::Agent)
    {
        let combo = coarse
            .resolve(&agent_choice::Tiers {
                node_choice: node.agent_choice.as_ref(),
                node_pin: node.pin_harness.as_deref(),
                node_harnesses: Some(&node.harnesses),
                ..run_tiers.clone()
            })
            .combo;
        let mut node_model = NodeModel::new(pipeline_node(node), combo.harness.clone());
        node_model.model = combo.model;
        node_models.push(node_model);
        if combo.harness != harness {
            nodes
                .entry(combo.harness)
                .or_default()
                .push(pipeline_node(node));
        }
    }
    RunHarnesses {
        harness,
        nodes,
        node_models,
    }
}

/// [`run_harnesses`] of the Run `run_id` already created, from what its
/// `RunStarted` froze and the pipeline it runs (its harness alone when that
/// pipeline cannot be read).
pub async fn run_harnesses_of(runs: &Runs, run_id: &str, run: &RunState) -> RunHarnesses {
    let path = crate::application::paths::archived_or_live_pipeline_yaml(runs, run, run_id);
    let pipeline = std::fs::read_to_string(&path)
        .ok()
        .and_then(|yaml| pdo_pipeline::domain::pipeline::parse_pipeline(&yaml).ok())
        .map(|parsed| parsed.pipeline);
    if pipeline.is_none() {
        warn!(
            "run {run_id}: its pipeline {} could not be read; its Affectation names its harness alone",
            path.display()
        );
    }
    run_harnesses(
        runs,
        run.project_id.as_deref(),
        author_of(run),
        run.agent_choice.as_ref(),
        run.harness.as_deref(),
        pipeline.as_ref(),
    )
    .await
}
