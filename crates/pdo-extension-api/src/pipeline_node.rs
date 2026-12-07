//! The nodes of a pipeline as an extension reads them (API 0.51, 0.53): what
//! [`AssignmentRequest`](crate::AssignmentRequest) and
//! [`PipelineHarnesses`](crate::PipelineHarnesses) name them with.

use serde::{Deserialize, Serialize};

/// What an agent node of a pipeline would launch (API 0.53): the harness and
/// the model the core resolves for it at its launch (its own Agent or pin,
/// the Run's, the Projet's, the Défaut of whoever starts it, the instance's),
/// for the person who asks. A node on a harness other than the Run's keeps
/// its own model.
///
/// `model` is `None` when no tier names one: the harness then picks its own
/// default. The wire form always carries the key (`"model": null`), so that
/// a reader sees the absence rather than guesses it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct NodeModel {
    pub node: PipelineNode,
    pub harness: String,
    #[serde(default)]
    pub model: Option<String>,
}

impl NodeModel {
    /// `node`, launched on `harness` with no explicit model.
    pub fn new(node: PipelineNode, harness: impl Into<String>) -> Self {
        Self {
            node,
            harness: harness.into(),
            model: None,
        }
    }

    /// The same node, on `model`.
    pub fn on_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }
}

/// A node of a pipeline, as people name it (API 0.51): its id, and the name
/// its pipeline gives it when it gives one (show its id otherwise).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PipelineNode {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl PipelineNode {
    /// The node `id`, without a name.
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: None,
        }
    }

    /// The same node, named `name`.
    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// How a person reads it: its name, else its id.
    pub fn label(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_model_names_its_harness_and_says_when_it_has_no_model() {
        let with = NodeModel::new(PipelineNode::new("a"), "pi").on_model("p/m");
        let without = NodeModel::new(PipelineNode::new("b").named("Bee"), "claude");
        assert_eq!(
            serde_json::to_value([&with, &without]).unwrap(),
            serde_json::json!([
                { "node": { "id": "a" }, "harness": "pi", "model": "p/m" },
                { "node": { "id": "b", "name": "Bee" }, "harness": "claude", "model": null },
            ])
        );
        let older: NodeModel =
            serde_json::from_value(serde_json::json!({ "node": { "id": "c" }, "harness": "pi" }))
                .unwrap();
        assert_eq!(older.model, None);
    }
}
