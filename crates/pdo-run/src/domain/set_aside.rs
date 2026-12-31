//! Whether a Run can be **mis de côté** (ADR-0133), and what a session
//! resumed after it reads first. Pure: the facts are gathered by the caller.

use pdo_extension_api::{
    SetAsideRefusal, SET_ASIDE_ALREADY, SET_ASIDE_CANNOT_RESUME, SET_ASIDE_EMBEDDED,
    SET_ASIDE_NODE_WORKING, SET_ASIDE_NOT_LIVE, SET_ASIDE_NO_CONVERSATION, SET_ASIDE_SANDBOXED,
};

use crate::domain::state::{NodeStatus, RunState, RunStatus};
use pdo_session::domain::names::HOSTED_NODE;

/// Why no node of a Run set aside is launched: only a person resumes it.
pub const HOLDS_ITS_NODES: &str =
    "the Run is set aside: answer one of its nodes or resume it first";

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
    /// Its agent has background work still open (CORE-532, ADR-0113): it
    /// waits on that work too, which a stopped session would kill.
    pub background_open: bool,
}

/// What the caller reads of a node's session for [`live_nodes`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SessionFacts {
    pub script: bool,
    pub resumes: bool,
    pub background_open: bool,
}

/// The laps of `run` that hold a session, as [`LiveNode`]s once `facts`
/// says what their session is (`node_id`, `iter`, its status): one per item
/// at work of a collection.
pub fn live_nodes(
    run: &RunState,
    facts: impl Fn(&str, i64, &NodeStatus) -> SessionFacts,
) -> Vec<LiveNode> {
    run.laps_at_work()
        .into_iter()
        .map(|lap| {
            let SessionFacts {
                script,
                resumes,
                background_open,
            } = facts(&lap.node_id, lap.iter, &lap.status);
            LiveNode {
                node_id: lap.node_id,
                iter: lap.iter,
                status: lap.status,
                script,
                resumes,
                background_open,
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
    Ok(check_with(run, on_provided, live, Asking::Person)?
        .into_iter()
        .map(|node| (node.node_id, node.iter))
        .collect())
}

/// A node to set aside, and whether it is **cut** at work (ADR-0133: the
/// deadline of a Drain ran out before it ended its turn).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AsideNode {
    pub node_id: String,
    pub iter: i64,
    pub cut: bool,
}

/// Who sets a Run aside, which changes what holds it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asking {
    /// A person, or a provider's set-aside: only a Run whose live nodes all
    /// wait for a person.
    Person,
    /// The Drain of its Runner (ADR-0133), before its deadline: a node that
    /// waits for a session slot, or no live node at all (between two nodes),
    /// holds nothing back; its next node launches where the Run moves. A node
    /// at work is still waited for.
    Drain,
    /// The Drain at its deadline: a node at work is **cut** too.
    DrainCutting,
}

/// [`check`], for whoever `asking` sets the Run aside.
pub fn check_with(
    run: &RunState,
    on_provided: bool,
    live: &[LiveNode],
    asking: Asking,
) -> Result<Vec<AsideNode>, SetAsideRefusal> {
    let (draining, cutting) = (asking != Asking::Person, asking == Asking::DrainCutting);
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
                    "{} cannot resume its conversation (its harness does not resume a \
                     session by its identity)",
                    named(&node.node_id)
                ),
            )
            .on_node(&node.node_id));
        }
    }
    if let Some(working) = live
        .iter()
        .find(|node| !cutting && node.status != NodeStatus::AwaitingUser)
    {
        return Err(SetAsideRefusal::new(
            SET_ASIDE_NODE_WORKING,
            format!("{} is at work", named(&working.node_id)),
        )
        .on_node(&working.node_id));
    }
    // CORE-532: a node shown waiting whose agent still has background work
    // open is at work too — its session stopped, that work would die.
    if let Some(working) = live.iter().find(|node| !cutting && node.background_open) {
        return Err(SetAsideRefusal::new(
            SET_ASIDE_NODE_WORKING,
            format!("{} has background work still open", named(&working.node_id)),
        )
        .on_node(&working.node_id));
    }
    if let Some(throttled) = run
        .nodes
        .values()
        .find(|node| !draining && node.status == NodeStatus::Waiting)
    {
        return Err(SetAsideRefusal::new(
            SET_ASIDE_NODE_WORKING,
            format!(
                "{} waits for a session slot to start",
                named(&throttled.node_id)
            ),
        )
        .on_node(&throttled.node_id));
    }
    if live.is_empty() && !draining {
        return Err(SetAsideRefusal::new(
            SET_ASIDE_NODE_WORKING,
            "no node of the Run waits for you: it is between two nodes",
        ));
    }
    let mut nodes: Vec<AsideNode> = live
        .iter()
        .map(|node| AsideNode {
            node_id: node.node_id.clone(),
            iter: node.iter,
            // Its background work dies with its session: cut too.
            cut: node.status != NodeStatus::AwaitingUser || node.background_open,
        })
        .collect();
    nodes.sort();
    Ok(nodes)
}

/// How people read the node `node_id` in a refusal: the agent of a session has
/// no name of a node.
pub fn named(node_id: &str) -> String {
    match node_id {
        HOSTED_NODE => "the agent of the session".to_string(),
        node_id => format!("the node {node_id}"),
    }
}

/// Whose agent reads the message of its resume: that of a node knows its Run,
/// that of a session only its session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    Run,
    Session,
}

impl Whose {
    /// Whose agent the node `node_id` runs.
    pub fn of_node(node_id: &str) -> Self {
        match node_id {
            HOSTED_NODE => Self::Session,
            _ => Self::Run,
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Run => "Run",
            Self::Session => "session",
        }
    }

    /// What its agent is told of its `folder` where it resumes.
    fn folder(self, folder: FolderThere, as_left: &str) -> String {
        match (folder, self) {
            (FolderThere::AsLeft, _) => format!(" and your files as they stood {as_left}."),
            (FolderThere::Empty, Self::Run) => format!(". {FOLDER_EMPTY}"),
            (FolderThere::Empty, Self::Session) => format!(". {SESSION_FOLDER_EMPTY}"),
        }
    }
}

/// The refusal of a node whose conversation the daemon's mirror lacks.
pub fn no_conversation(node_id: &str) -> SetAsideRefusal {
    SetAsideRefusal::new(
        SET_ASIDE_NO_CONVERSATION,
        format!(
            "the conversation of {} is not in the daemon's mirror",
            named(node_id)
        ),
    )
    .on_node(node_id)
}

/// What a Run finds of its files where it resumes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderThere {
    /// Its files as it left them: its Point de reprise restored, or, for a
    /// Run sans dépôt, the folder it left there.
    AsLeft,
    /// Nothing: a Run sans dépôt keeps no Point de reprise of its folder.
    Empty,
}

/// What an agent whose folder is empty where it resumes is told of it.
pub const FOLDER_EMPTY: &str =
    "This Run has no repository, so its working folder did not follow: it is empty now, whatever \
     you had written there is gone. Your conversation, your inputs and your artifacts (your \
     outputs, your live artifacts) are there: make again what you still need.";

/// [`FOLDER_EMPTY`], to the agent of a session.
pub const SESSION_FOLDER_EMPTY: &str =
    "This session has no repository, so its working folder did not follow: it is empty now, \
     whatever you had written there is gone. Your conversation and your live artifacts are there: \
     make again what you still need.";

/// What the agent of a session without a repository reads at its launch where
/// its place may be given back: only its live artifacts (`live_dir`) follow it.
pub fn session_folder_may_not_last(live_dir: &str) -> String {
    format!(
        "This session has no repository, and it may resume on another machine once it has waited \
         for a person: its working folder is empty there, only your conversation and your live \
         artifacts follow. Write whatever matters in your live artifacts folder, `{live_dir}/` \
         (`PDO_LIVE_DIR`), as you go."
    )
}

/// Where a session resumed on another machine finds what its launch prompt
/// named by absolute path: its `working_dir`, and the folder of `run_id`
/// (`run_dir`), as its Runner sees them. Its conversation only knows the
/// former ones.
pub fn folders_now(run_id: &str, working_dir: &str, run_dir: &str) -> String {
    format!(
        "Your working directory is `{working_dir}`. Every absolute path your prompt gave in the \
         folder of this Run (`.../{run_id}/...`: your inputs, your outputs, your live artifacts) \
         is now under `{run_dir}/`: read and write there, never at a former path."
    )
}

/// [`folders_now`], to the agent of a session: it knows its live artifacts
/// folder by `PDO_LIVE_DIR`.
pub fn session_folders_now(working_dir: &str, live_dir: &str) -> String {
    format!(
        "Your working directory is `{working_dir}`, your live artifacts folder (`PDO_LIVE_DIR`) \
         `{live_dir}`: read and write there, never at a former path."
    )
}

/// What a session resumed after its Run was set aside reads first: where it
/// was, where it is and what is in its `folder`, where its paths are
/// (`folders`, [`folders_now`]), the `news` of the secret it requested, and
/// the person's answer when there is one (after a blank line, so it reads as
/// the person's turn).
pub fn resumed_message(
    whose: Whose,
    from: Option<&str>,
    to: &str,
    (folder, folders): (FolderThere, &str),
    news: Option<&str>,
    answer: Option<&str>,
) -> String {
    let from = match from {
        Some(from) if from != to => format!("its place on Runner `{from}` was given back; "),
        _ => String::new(),
    };
    let then = match (news, answer) {
        (Some(news), Some(_)) => format!("{news} The person's answer follows."),
        (Some(news), None) => news.to_string(),
        (None, Some(_)) => "The person's answer follows.".to_string(),
        (None, None) => "Nobody answered yet: wait for the person's answer as before.".to_string(),
    };
    let files = whose.folder(folder, "at your last turn end");
    let noun = whose.noun();
    let head = format!(
        "PDO set this {noun} aside while it waited for a person: its session was stopped and \
         {from}it resumes now on Runner `{to}`, with your conversation{files} \
         {folders} {then}"
    );
    let head = pdo_harness::steering::runtime_message(&head);
    match answer {
        Some(answer) => format!("{head}\n\n{ANSWER_MARK}\n{answer}"),
        None => head,
    }
}

/// What a session cut at work by the Drain of its Runner reads first when
/// it resumes (ADR-0133): where it was, where it is, where its paths are
/// (`folders`, [`folders_now`]), and that its last command may have been cut.
pub fn cut_message(
    whose: Whose,
    from: Option<&str>,
    to: &str,
    (folder, folders): (FolderThere, &str),
) -> String {
    let from = match from {
        Some(from) => format!("Runner `{from}`"),
        None => "its Runner".to_string(),
    };
    let files = whose.folder(folder, "when it was stopped");
    let noun = whose.noun();
    pdo_harness::steering::runtime_message(&format!(
        "PDO moved this {noun} off {from}, which was drained (stopped), while you were at work: \
         your session was stopped and it resumes now on Runner `{to}`, with your \
         conversation{files} {folders} Your last command may have been cut: check what it did \
         and run it again if needed. Carry on with your task."
    ))
}

/// The line between PDO's words and the person's answer in the first
/// message of a resumed session: the Conversation shows them apart.
pub const ANSWER_MARK: &str = "[pdo-answer]";

#[cfg(test)]
mod background_work_tests;
#[cfg(test)]
mod collection_tests;
#[cfg(test)]
mod message_tests;
#[cfg(test)]
mod tests;
