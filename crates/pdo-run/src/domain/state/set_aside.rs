//! A Run **mis de côté** (ADR-0133): its sessions stopped, its Affectation
//! given back, its nodes still `AwaitingUser`. What its journal says of it,
//! from its `RunSetAside` to the `RunResumeDone` of its **Reprise**.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Where a Run set aside stands (`run.set_aside` on the wire). Absent for a
/// Run on its Runner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SetAside {
    /// When it was set aside.
    pub since: String,
    /// The provider's id of the Runner it gave its place back to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub runner: Option<String>,
    /// How the provider names that Runner to people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub runner_name: Option<String>,
    pub phase: SetAsidePhase,
    /// The Run has no repository: its folder stays on the Runner it left,
    /// and does not follow it to another one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub no_repo: bool,
    /// When a person first asked for its Reprise (an answer, Resume, a
    /// message to its Pipeline Manager): the order of the Runs that wait for
    /// a Runner to resume.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub resume_asked_at: Option<String>,
    /// The Runner its Reprise goes to, how people read it, while `resuming`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub resuming_on: Option<String>,
    /// The answers kept until its sessions are back, one per node.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<KeptAnswer>>", optional)]
    pub answers: Vec<KeptAnswer>,
    /// Why its last Reprise was refused, when it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub refusal: Option<String>,
    /// Its place among the Runs that wait for a Runner to resume, `1` for the
    /// next; set on the way out (`GET /runs`, `GET /runs/{id}`), while
    /// `waiting` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub queue_rank: Option<u32>,
    /// The nodes cut at work by the Drain of its Runner (ADR-0133): their
    /// sessions resume at once, told their last command may have been cut.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub cut: Vec<String>,
    /// Why it waits, while `waiting`, when PDO knows better than "every
    /// Runner that carries it is full": the Runner it was given to drains.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub waits_because: Option<String>,
}

/// How far the Reprise of a Run set aside went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum SetAsidePhase {
    /// Set aside, nobody asked for its Reprise yet (or it was refused).
    SetAside,
    /// Its Reprise was asked, no Runner has a place: it waits, ahead of the
    /// new Runs.
    Waiting,
    /// A Runner took it: its Point de reprise and its sessions come back.
    Resuming,
}

/// An answer to a node set aside, kept in the journal until its session is
/// back (`RunResumeAsked.answer`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct KeptAnswer {
    pub node_id: String,
    pub iter: i64,
    pub text: String,
}

/// The last Reprise of a Run (`run.last_resume` on the wire): where from,
/// where to, how long it took.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LastResume {
    /// When its sessions were back.
    pub at: String,
    /// How the provider names the Runner it resumed on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub runner_name: Option<String>,
    /// How the provider names the Runner it was set aside from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from_name: Option<String>,
    /// From the first ask of its Reprise to its sessions back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub took_ms: Option<u64>,
    /// The nodes it resumed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub nodes: Vec<String>,
    /// Its folder is empty where it resumed: a Run without a repository
    /// whose files stayed on the Runner it left.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub folder_empty: bool,
}

impl SetAside {
    /// Keep `answer`, replacing an earlier one to the same node.
    pub fn keep(&mut self, answer: KeptAnswer) {
        self.answers.retain(|kept| kept.node_id != answer.node_id);
        self.answers.push(answer);
    }

    /// The answer kept for `node_id`, if any.
    pub fn answer_to(&self, node_id: &str) -> Option<&KeptAnswer> {
        self.answers.iter().find(|kept| kept.node_id == node_id)
    }
}
