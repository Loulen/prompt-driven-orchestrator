//! The names a delivery commit is written under (CORE-567): the Run's and the
//! Node's, as the Run state holds them when the Node is delivered.

use pdo_workspace::domain::worktree_layout::DeliveryNames;

use crate::domain::placeholder_name::is_placeholder_run_name;
use crate::domain::state::RunState;

/// The Run's name (its current one, a rename included), else its Pipeline's,
/// also while the Run still carries its placeholder name, which says less;
/// the Node's name when it has a non-blank one, else `None` (the commit then
/// shows its id).
pub fn delivery_names(run: &RunState, node_id: &str) -> DeliveryNames {
    let non_blank = |name: &Option<String>| name.clone().filter(|n| !n.trim().is_empty());
    DeliveryNames {
        run: non_blank(&run.name)
            .filter(|n| !is_placeholder_run_name(n))
            .unwrap_or_else(|| run.pipeline_name.clone()),
        node: run
            .node_defs
            .iter()
            .find(|def| def.id == node_id)
            .and_then(|def| non_blank(&def.name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::NodeDefInfo;

    fn node(id: &str, name: Option<&str>) -> NodeDefInfo {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": name, "node_type": "agent",
            "view_x": null, "view_y": null, "inputs": [], "outputs": [],
        }))
        .unwrap()
    }

    #[test]
    fn an_unnamed_run_and_node_fall_back_to_the_pipeline_and_the_id() {
        let mut run = RunState::new("r".into(), "Auto implement-loop".into());
        run.node_defs = vec![node("w", None)];
        assert_eq!(
            delivery_names(&run, "w"),
            DeliveryNames {
                run: "Auto implement-loop".into(),
                node: None,
            }
        );
    }

    #[test]
    fn a_renamed_run_and_a_named_node_use_their_current_names() {
        let mut run = RunState::new("r".into(), "p".into());
        run.name = Some("FP names".into());
        run.node_defs = vec![node("other", Some("Other")), node("w", Some("Writer"))];
        assert_eq!(
            delivery_names(&run, "w"),
            DeliveryNames {
                run: "FP names".into(),
                node: Some("Writer".into()),
            }
        );
    }

    #[test]
    fn a_placeholder_run_name_falls_back_to_the_pipeline() {
        let mut run = RunState::new("r".into(), "p".into());
        run.name = Some("Untitled run 20261218-081407".into());
        assert_eq!(delivery_names(&run, "w").run, "p");
    }

    #[test]
    fn a_blank_run_name_falls_back_to_the_pipeline() {
        let mut run = RunState::new("r".into(), "p".into());
        run.name = Some("  ".into());
        run.node_defs = vec![node("w", Some(" "))];
        assert_eq!(delivery_names(&run, "w").run, "p");
        assert_eq!(delivery_names(&run, "w").node, None);
    }
}
