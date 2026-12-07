//! The harnesses a pipeline would launch (API 0.51), read before any Run
//! exists: what [`Host::pipeline_harnesses`](crate::Host::pipeline_harnesses)
//! answers for a Run about to be created, resolved as the core resolves the
//! Run it would create. A preview of the Affectation: the same
//! [`harness`](PipelineHarnesses::harness),
//! [`harnesses`](PipelineHarnesses::harnesses) and
//! [`harness_nodes`](PipelineHarnesses::harness_nodes) the
//! [`AssignmentRequest`](crate::AssignmentRequest) of that Run would carry.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};

use crate::{NodeModel, PipelineNode};

/// The Agent a Run names at its creation, as `POST /runs` takes it
/// (`agent_choice`, tagged by `mode`): a named agentic profile, or a
/// combination of its own. No choice (`None` where it is asked) inherits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
#[non_exhaustive]
pub enum RunAgentChoice {
    /// The agentic profile `profile_id`, read when the Run resolves it.
    Profile { profile_id: String },
    /// A combination of its own: a harness, and optionally a model and an
    /// effort.
    Custom {
        harness: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        effort: Option<String>,
    },
}

impl RunAgentChoice {
    /// The agentic profile `profile_id`.
    pub fn profile(profile_id: impl Into<String>) -> Self {
        Self::Profile {
            profile_id: profile_id.into(),
        }
    }

    /// A combination of its own on `harness`, without model nor effort.
    pub fn custom(harness: impl Into<String>) -> Self {
        Self::Custom {
            harness: harness.into(),
            model: None,
            effort: None,
        }
    }
}

/// The Run an extension previews
/// ([`Host::pipeline_harnesses`](crate::Host::pipeline_harnesses)): the
/// pipeline of the library it would run and the choices made at its
/// creation, as `POST /runs` takes them.
///
/// The core resolves them for the Actor who asks as it resolves the Run that
/// Actor creates so (`Node → Run → Projet → Défaut of the Actor → instance`,
/// the agentic profiles read where they are named). Nothing is created,
/// nothing is asked of a provider of Runners. It first asks `pipeline` ×
/// `read` on the pipeline, then `project` × `read` on the Projet it names: a
/// refusal that conceals answers `404`, as an unknown pipeline or Projet
/// does; another answers `403` with its sentence. An id that is not a plain
/// name of the library is unknown. It reads the pipeline and the settings:
/// await it from a route or a task, not from a hook.
/// It reads back from its wire form (`{"pipeline_id", "project_id"?,
/// "harness"?, "agent_choice"?}`), for a route that previews.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HarnessesQuery {
    /// The id of the pipeline, in the library.
    pub pipeline_id: String,
    /// The Projet it would be launched in; `None`: in no Projet. Name it:
    /// unlike a creation, a preview has no repository to infer it from. A
    /// Projet that no longer exists is unknown (`404`), where a creation
    /// would launch in no Projet.
    #[serde(default)]
    pub project_id: Option<String>,
    /// The harness it would name (`harness`).
    #[serde(default)]
    pub harness: Option<String>,
    /// The Agent it would name (`agent_choice`), which wins over `harness`.
    #[serde(default)]
    pub agent_choice: Option<RunAgentChoice>,
}

impl HarnessesQuery {
    /// A Run of the pipeline `pipeline_id` that names nothing: it inherits.
    pub fn new(pipeline_id: impl Into<String>) -> Self {
        Self {
            pipeline_id: pipeline_id.into(),
            ..Self::default()
        }
    }

    /// The same Run, launched in the Projet `project_id`.
    pub fn in_project(mut self, project_id: impl Into<String>) -> Self {
        self.project_id = Some(project_id.into());
        self
    }

    /// The same Run, naming the harness `harness`.
    pub fn on_harness(mut self, harness: impl Into<String>) -> Self {
        self.harness = Some(harness.into());
        self
    }

    /// The same Run, naming the Agent `choice`.
    pub fn with_agent(mut self, choice: RunAgentChoice) -> Self {
        self.agent_choice = Some(choice);
        self
    }
}

/// The harnesses a pipeline would launch: the answer of
/// [`Host::pipeline_harnesses`](crate::Host::pipeline_harnesses), shaped as
/// the [`AssignmentRequest`](crate::AssignmentRequest) of the Run would
/// carry them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PipelineHarnesses {
    /// The harness the Run would run on
    /// ([`AssignmentRequest::harness`](crate::AssignmentRequest::harness)).
    pub harness: String,
    /// Every harness its nodes could launch, `harness` first
    /// ([`AssignmentRequest::harnesses`](crate::AssignmentRequest::harnesses)).
    pub harnesses: Vec<String>,
    /// For each harness but `harness`, the agent nodes that would run on it,
    /// in pipeline order
    /// ([`AssignmentRequest::harness_nodes`](crate::AssignmentRequest::harness_nodes)).
    #[serde(default)]
    pub harness_nodes: BTreeMap<String, Vec<PipelineNode>>,
    /// The harness and the model each agent node would launch (API 0.53), in
    /// pipeline order, the nodes on `harness` included
    /// ([`AssignmentRequest::node_models`](crate::AssignmentRequest::node_models)).
    #[serde(default)]
    pub node_models: Vec<NodeModel>,
}

impl PipelineHarnesses {
    /// A Run on `harness` alone.
    pub fn new(harness: impl Into<String>) -> Self {
        let harness = harness.into();
        Self {
            harnesses: vec![harness.clone()],
            harness,
            harness_nodes: BTreeMap::new(),
            node_models: Vec::new(),
        }
    }

    /// The same Run, with `node_model` among the agent nodes it would launch
    /// (added after the others).
    pub fn with_node_model(mut self, node_model: NodeModel) -> Self {
        self.node_models.push(node_model);
        self
    }

    /// The same Run, `node` running on `other`, a harness that is not its
    /// own (added after the others, once). A node on the Run's own harness
    /// is not listed: the same Run is answered.
    pub fn with_node_on(mut self, other: impl Into<String>, node: PipelineNode) -> Self {
        let other = other.into();
        if other == self.harness {
            return self;
        }
        if !self.harnesses.contains(&other) {
            self.harnesses.push(other.clone());
            self.harnesses[1..].sort();
        }
        self.harness_nodes.entry(other).or_default().push(node);
        self
    }
}

/// Why the harnesses of a pipeline were not read: an HTTP status and a
/// message a person reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HarnessesUnread {
    /// `400` a query that names no pipeline, `403` a read refused, `404` a
    /// pipeline or a Projet unknown (or that the caller may not know of),
    /// `500` a pipeline that does not parse or a store that fails, `503` no
    /// host to ask.
    pub status: u16,
    pub message: String,
}

impl HarnessesUnread {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    /// `503`: nothing to ask.
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(503, message)
    }

    /// This refusal, as the future a read answers.
    pub fn into_read(self) -> PipelineHarnessesRead {
        Box::pin(std::future::ready(Err(self)))
    }
}

impl std::fmt::Display for HarnessesUnread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.message, self.status)
    }
}

impl std::error::Error for HarnessesUnread {}

/// What [`Host::pipeline_harnesses`](crate::Host::pipeline_harnesses) answers.
pub type PipelineHarnessesRead =
    Pin<Box<dyn Future<Output = Result<PipelineHarnesses, HarnessesUnread>> + Send>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_choice_reads_as_post_runs_takes_it() {
        let profile: RunAgentChoice =
            serde_json::from_value(serde_json::json!({ "mode": "profile", "profile_id": "p1" }))
                .unwrap();
        assert_eq!(profile, RunAgentChoice::profile("p1"));
        assert_eq!(
            serde_json::to_value(RunAgentChoice::custom("pi")).unwrap(),
            serde_json::json!({ "mode": "custom", "harness": "pi" })
        );
    }

    #[test]
    fn a_query_names_the_choices_of_the_creation() {
        let query = HarnessesQuery::new("review")
            .in_project("prj-1")
            .on_harness("opencode")
            .with_agent(RunAgentChoice::profile("fast"));
        assert_eq!(query.pipeline_id, "review");
        assert_eq!(query.project_id.as_deref(), Some("prj-1"));
        assert_eq!(query.harness.as_deref(), Some("opencode"));
        assert_eq!(query.agent_choice, Some(RunAgentChoice::profile("fast")));
    }

    #[test]
    fn the_harnesses_of_a_pipeline_name_the_run_s_first_then_the_others_in_name_order() {
        let read = PipelineHarnesses::new("claude")
            .with_node_on("pi", PipelineNode::new("a"))
            .with_node_on("opencode", PipelineNode::new("b").named("Bee"))
            .with_node_on("pi", PipelineNode::new("c"));
        assert_eq!(read.harnesses, ["claude", "opencode", "pi"]);
        assert_eq!(read.harness_nodes["pi"].len(), 2);
        assert_eq!(read.harness_nodes["opencode"][0].label(), "Bee");
        let same = read.clone().with_node_on("claude", PipelineNode::new("d"));
        assert_eq!(same, read, "a node on the Run's own harness is not listed");
    }

    #[test]
    fn the_models_of_a_pipeline_keep_the_order_and_the_absence_of_a_model() {
        let read = PipelineHarnesses::new("pi")
            .with_node_model(NodeModel::new(PipelineNode::new("a"), "pi").on_model("p/one"))
            .with_node_model(NodeModel::new(PipelineNode::new("b"), "opencode"));
        let models: Vec<Option<&str>> = read
            .node_models
            .iter()
            .map(|n| n.model.as_deref())
            .collect();
        assert_eq!(models, [Some("p/one"), None]);
        let older: PipelineHarnesses =
            serde_json::from_value(serde_json::json!({ "harness": "pi", "harnesses": ["pi"] }))
                .unwrap();
        assert!(older.node_models.is_empty());
    }

    #[test]
    fn a_query_reads_back_from_its_wire_form() {
        let query: HarnessesQuery = serde_json::from_value(serde_json::json!({
            "pipeline_id": "review",
            "agent_choice": { "mode": "custom", "harness": "pi" },
        }))
        .unwrap();
        assert_eq!(
            query,
            HarnessesQuery::new("review").with_agent(RunAgentChoice::custom("pi"))
        );
    }

    #[tokio::test]
    async fn a_refusal_answers_its_status() {
        let unread = HarnessesUnread::unavailable("none").into_read().await;
        assert_eq!(unread.unwrap_err().status, 503);
    }
}
