//! Whether a Run can be **mis de côté** (ADR-0133), and what a session
//! resumed after it reads first. Pure: the facts are gathered by the caller.

use pdo_extension_api::{
    SetAsideRefusal, SET_ASIDE_ALREADY, SET_ASIDE_CANNOT_RESUME, SET_ASIDE_EMBEDDED,
    SET_ASIDE_NODE_WORKING, SET_ASIDE_NOT_LIVE, SET_ASIDE_NO_CONVERSATION, SET_ASIDE_SANDBOXED,
};

use crate::domain::state::{NodeStatus, RunState, RunStatus};

/// What the caller knows of a node that holds a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveNode {
    pub node_id: String,
    pub iter: i64,
    pub status: NodeStatus,
    /// A `script` node: no conversation to resume.
    pub script: bool,
    /// Its frozen harness resumes a session by its identity, and the node
    /// has one.
    pub resumes: bool,
}

/// The nodes of `run` that hold a session, as [`LiveNode`]s once `facts`
/// says whether each one resumes `(script, resumes)`.
pub fn live_nodes(run: &RunState, facts: impl Fn(&str, i64) -> (bool, bool)) -> Vec<LiveNode> {
    run.nodes
        .values()
        .filter(|node| node.status.holds_session())
        .map(|node| {
            let (script, resumes) = facts(&node.node_id, node.iter);
            LiveNode {
                node_id: node.node_id.clone(),
                iter: node.iter,
                status: node.status.clone(),
                script,
                resumes,
            }
        })
        .collect()
}

/// Whether `run`, on a provided Runner when `on_provided`, can be set aside
/// with its live nodes `live`: the nodes to set aside, or why not. A node at
/// work refuses with [`SET_ASIDE_NODE_WORKING`]: the caller waits for it when
/// a delay was granted. The nodes in id order.
pub fn check(
    run: &RunState,
    on_provided: bool,
    live: &[LiveNode],
) -> Result<Vec<(String, i64)>, SetAsideRefusal> {
    if run.affectation.set_aside.is_some() {
        return Err(SetAsideRefusal::new(
            SET_ASIDE_ALREADY,
            "the Run is already set aside",
        ));
    }
    if !matches!(run.status, RunStatus::Running | RunStatus::AwaitingUser) {
        return Err(SetAsideRefusal::new(
            SET_ASIDE_NOT_LIVE,
            format!(
                "the Run is {}: only a Run running or awaiting you on its Runner is set aside",
                serde_json::to_value(&run.status)
                    .ok()
                    .and_then(|v| v.as_str().map(String::from))
                    .unwrap_or_default()
            ),
        ));
    }
    if !run.sandbox.is_off() {
        return Err(SetAsideRefusal::new(
            SET_ASIDE_SANDBOXED,
            "the Run is sandboxed: it stays on the embedded Runner",
        ));
    }
    if !on_provided {
        return Err(SetAsideRefusal::new(
            SET_ASIDE_EMBEDDED,
            "the Run is on the embedded Runner: it takes no place on a provided one",
        ));
    }
    for node in live {
        if node.script || !node.resumes {
            return Err(SetAsideRefusal::new(
                SET_ASIDE_CANNOT_RESUME,
                format!(
                    "the node {} cannot resume its conversation (its harness does not resume a \
                     session by its identity)",
                    node.node_id
                ),
            )
            .on_node(&node.node_id));
        }
    }
    if let Some(working) = live
        .iter()
        .find(|node| node.status != NodeStatus::AwaitingUser)
    {
        return Err(SetAsideRefusal::new(
            SET_ASIDE_NODE_WORKING,
            format!("the node {} is at work", working.node_id),
        )
        .on_node(&working.node_id));
    }
    if let Some(throttled) = run
        .nodes
        .values()
        .find(|node| node.status == NodeStatus::Waiting)
    {
        return Err(SetAsideRefusal::new(
            SET_ASIDE_NODE_WORKING,
            format!(
                "the node {} waits for a session slot to start",
                throttled.node_id
            ),
        )
        .on_node(&throttled.node_id));
    }
    if live.is_empty() {
        return Err(SetAsideRefusal::new(
            SET_ASIDE_NODE_WORKING,
            "no node of the Run waits for you: it is between two nodes",
        ));
    }
    let mut nodes: Vec<(String, i64)> = live
        .iter()
        .map(|node| (node.node_id.clone(), node.iter))
        .collect();
    nodes.sort();
    Ok(nodes)
}

/// The refusal of a node whose conversation the daemon's mirror lacks.
pub fn no_conversation(node_id: &str) -> SetAsideRefusal {
    SetAsideRefusal::new(
        SET_ASIDE_NO_CONVERSATION,
        format!("the conversation of the node {node_id} is not in the daemon's mirror"),
    )
    .on_node(node_id)
}

/// What a session resumed after its Run was set aside reads first: where it
/// was, where it is, and the person's answer when there is one (after a
/// blank line, so it reads as the person's turn).
pub fn resumed_message(from: Option<&str>, to: &str, answer: Option<&str>) -> String {
    let from = match from {
        Some(from) if from != to => format!("its place on Runner `{from}` was given back; "),
        _ => String::new(),
    };
    let then = match answer {
        Some(_) => "The person's answer follows.",
        None => "Nobody answered yet: wait for the person's answer as before.",
    };
    let head = format!(
        "PDO set this Run aside while it waited for a person: its session was stopped and \
         {from}it resumes now on Runner `{to}`, with your conversation and your files as they \
         stood at your last turn end. Your working directory may have changed. {then}"
    );
    let head = pdo_harness::steering::runtime_message(&head);
    match answer {
        Some(answer) => format!("{head}\n\n{ANSWER_MARK}\n{answer}"),
        None => head,
    }
}

/// The line between PDO's words and the person's answer in the first
/// message of a resumed session: the Conversation shows them apart.
pub const ANSWER_MARK: &str = "[pdo-answer]";

#[cfg(test)]
mod tests;
