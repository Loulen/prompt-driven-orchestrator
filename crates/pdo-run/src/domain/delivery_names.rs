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
