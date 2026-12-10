//! The background work of a waiting node holds its Run back (CORE-532).

use super::tests::run;
use super::*;

/// CORE-532: a node shown waiting whose agent still has background work open
/// holds the Run back like a node at work, until a Drain's deadline cuts it.
#[test]
fn a_waiting_node_with_background_work_open_is_at_work() {
    let r = run(
        RunStatus::AwaitingUser,
        &[("a", "awaiting_user"), ("b", "awaiting_user")],
    );
    let live = live_nodes(&r, |node_id, _, status| {
        assert_eq!(*status, NodeStatus::AwaitingUser);
        SessionFacts {
            resumes: true,
            background_open: node_id == "b",
            ..SessionFacts::default()
        }
    });
    let refused = check(&r, true, &live).unwrap_err();
    assert_eq!(refused.code, SET_ASIDE_NODE_WORKING);
    assert_eq!(refused.node_id.as_deref(), Some("b"));
    assert!(refused.reason.contains("background work"), "{refused}");
    let refused = check_with(&r, true, &live, Asking::Drain).unwrap_err();
    assert_eq!(refused.node_id.as_deref(), Some("b"));

    let nodes = check_with(&r, true, &live, Asking::DrainCutting).unwrap();
    assert_eq!(
        nodes
            .iter()
            .map(|n| (n.node_id.as_str(), n.cut))
            .collect::<Vec<_>>(),
        vec![("a", false), ("b", true)]
    );
}
