//! What the core asks a Runner provider: the Affectation of a Run
//! ([`RunnerProvider::assign`](crate::RunnerProvider::assign)).

use std::collections::BTreeMap;

use crate::{Actor, NodeModel, PipelineNode, RunnerId, UnfitRunner};

/// What the core asks a provider when a Run is created, or when a node of a
/// Run whose Runner was lost is relaunched.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AssignmentRequest {
    /// The Run to assign.
    pub run_id: String,
    /// The Projet the Run is in, if any.
    pub project_id: Option<String>,
    /// Who starts the Run, `None` when nobody is known (a Run older than its
    /// creator's record). A relaunch ([`relaunch_of`](Self::relaunch_of)) and
    /// a Reprise ([`previous_runner`](Self::previous_runner)) are asked as the
    /// Run's creator, whoever relaunches it.
    pub actor: Option<Actor>,
    /// Whether the Run is sandboxed. A sandboxed Run always stays on the
    /// embedded Runner: the core ignores any other answer, but a refusal that
    /// says it holds for it ([`AssignmentRefusal::sandboxed_too`](crate::AssignmentRefusal::sandboxed_too)).
    pub sandboxed: bool,
    /// Whether the embedded Runner does not take this Run: an extension
    /// imposes the Sandbox there
    /// ([`Host::impose_sandbox`](crate::Host::impose_sandbox)) and this Run
    /// stays out of one (its creation chose `off`, or it already ran without
    /// one on a provided Runner). Name a Runner, or answer
    /// [`Assignment::Wait`](crate::Assignment::Wait); [`Assignment::Embedded`](crate::Assignment::Embedded) makes it wait too.
    pub embedded_excluded: bool,
    /// The Runner the Run was on, when the request is a relaunch after that
    /// Runner was lost: a provider may give it back when it is there again,
    /// before any other. Whichever Runner it names, the embedded one
    /// included, the node resumes its conversation from the daemon's mirror.
    pub relaunch_of: Option<RunnerId>,
    /// The Runner the Run was on before it was set aside, when the request
    /// is its **Reprise** (ADR-0133): a provider may prefer it when it has a
    /// place. A Reprise that waits ([`Assignment::Wait`](crate::Assignment::Wait)) is asked again
    /// ahead of the new Runs.
    pub previous_runner: Option<RunnerId>,
    /// Whether the Run already waits for a place (API 0.46): the core asks
    /// again after [`Host::runner_place_freed`](crate::Host::runner_place_freed)
    /// or a restart of the daemon.
    pub waiting: bool,
    /// The harness the Run runs on (API 0.46): the one its Agent names, an
    /// inherited choice resolved as its nodes resolve it (the Projet, the
    /// default of whoever starts it, the instance). A node pinned to another
    /// harness runs on that one: [`Self::harnesses`] names them all. Set by
    /// the core on every request; `None` only from a request built without
    /// it.
    pub harness: Option<String>,
    /// Every harness the Run's nodes can launch (API 0.47): [`Self::harness`]
    /// first, then each other one a node of its pipeline resolves to (its
    /// own Agent, the harness it pins), once each, in name order. A Runner
    /// that lacks one of them would interrupt that node at its launch. The
    /// Pipeline Manager, started on demand, resolves its own. Set by the
    /// core on every request; empty only from a request built without it.
    pub harnesses: Vec<String>,
    /// For each harness of [`Self::harnesses`] but [`Self::harness`], the
    /// agent nodes of its pipeline that run on it (API 0.51), in the order
    /// the pipeline lists them: the nodes to name when a Runner lacks that
    /// harness. Set by the core on every request; empty only from a request
    /// built without it, or for a Run whose nodes all run on its harness.
    pub harness_nodes: BTreeMap<String, Vec<PipelineNode>>,
    /// The harness and the model of every agent node of its pipeline (API
    /// 0.53), in the order the pipeline lists them, the nodes on the Run's
    /// own harness included. Set by the core on every request; empty only
    /// from a request built without it, or for a pipeline without agent
    /// node.
    pub node_models: Vec<NodeModel>,
    /// Whether the Run has no repository (contract 1.11): the Runner clones
    /// nothing and makes it an empty folder. A Runner carries it once its pdo
    /// is recent enough ([`Self::unfit`]).
    pub without_repository: bool,
    /// Whether the Run is that of a session an extension opened (contract
    /// 1.13): one interactive agent, which holds its place until the session
    /// is terminated. A Runner carries it once its pdo is recent enough
    /// ([`Self::unfit`]).
    pub session: bool,
    /// Whether the Run holds no place (contract 1.18): the support agent of a
    /// person, [`Self::session`] too. Count it in no Runner's places nor in
    /// what you show of them, keep it out of your queue, and name a Runner
    /// even when every place is taken. It never waits: with no Runner able to
    /// carry it, answer
    /// [`Assignment::Refused`](crate::Assignment::Refused) saying why, which
    /// its person reads. An [`Assignment::Wait`](crate::Assignment::Wait) is
    /// taken as a refusal, then forgotten
    /// ([`RunnerProvider::forget`](crate::RunnerProvider::forget)).
    pub holds_no_place: bool,
    /// The Runners the core knows cannot carry this Run, each with why
    /// (contract 1.11): too old for a Run without a repository, or for that of
    /// a session. Name another
    /// one, or answer [`Assignment::Wait`](crate::Assignment::Wait) or [`Assignment::Refused`](crate::Assignment::Refused). A Runner
    /// named before the core knew it is forgotten
    /// ([`RunnerProvider::forget`](crate::RunnerProvider::forget)) and the Run asked again at once, with that
    /// Runner here; named again, it is as if it could not host the Run
    /// ([`RunnerProvider::embedded_takes_runs`](crate::RunnerProvider::embedded_takes_runs)).
    pub unfit: Vec<UnfitRunner>,
}

impl AssignmentRequest {
    pub fn new(run_id: impl Into<String>) -> Self {
        Self {
            run_id: run_id.into(),
            project_id: None,
            actor: None,
            sandboxed: false,
            embedded_excluded: false,
            relaunch_of: None,
            previous_runner: None,
            waiting: false,
            harness: None,
            harnesses: Vec::new(),
            harness_nodes: BTreeMap::new(),
            node_models: Vec::new(),
            without_repository: false,
            session: false,
            holds_no_place: false,
            unfit: Vec::new(),
        }
    }

    pub fn in_project(mut self, project_id: Option<String>) -> Self {
        self.project_id = project_id;
        self
    }

    pub fn by(mut self, actor: Option<Actor>) -> Self {
        self.actor = actor;
        self
    }

    pub fn sandboxed(mut self, sandboxed: bool) -> Self {
        self.sandboxed = sandboxed;
        self
    }

    /// Whether the embedded Runner does not take the Run
    /// ([`Self::embedded_excluded`]).
    pub fn excluding_embedded(mut self, excluded: bool) -> Self {
        self.embedded_excluded = excluded;
        self
    }

    pub fn relaunching(mut self, lost: Option<RunnerId>) -> Self {
        self.relaunch_of = lost;
        self
    }

    /// The Reprise of a Run set aside from `previous` ([`Self::previous_runner`]).
    pub fn resuming(mut self, previous: Option<RunnerId>) -> Self {
        self.previous_runner = previous;
        self
    }

    /// Whether the Run has no repository ([`Self::without_repository`]).
    pub fn without_repository(mut self, without: bool) -> Self {
        self.without_repository = without;
        self
    }

    /// Whether the Run is that of a session ([`Self::session`]).
    pub fn of_session(mut self, session: bool) -> Self {
        self.session = session;
        self
    }

    /// Whether the Run holds no place ([`Self::holds_no_place`]).
    pub fn holding_no_place(mut self, none: bool) -> Self {
        self.holds_no_place = none;
        self
    }

    pub fn waiting(mut self, waiting: bool) -> Self {
        self.waiting = waiting;
        self
    }

    pub fn on_harness(mut self, harness: impl Into<String>) -> Self {
        self.harness = Some(harness.into());
        self
    }

    /// Every harness the Run's nodes can launch ([`Self::harnesses`]).
    pub fn launching(mut self, harnesses: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.harnesses = harnesses.into_iter().map(Into::into).collect();
        self
    }

    /// The nodes that run on each harness but the Run's
    /// ([`Self::harness_nodes`]).
    pub fn with_harness_nodes(mut self, nodes: BTreeMap<String, Vec<PipelineNode>>) -> Self {
        self.harness_nodes = nodes;
        self
    }

    /// The harness and model of each agent node ([`Self::node_models`]).
    pub fn with_node_models(mut self, node_models: Vec<NodeModel>) -> Self {
        self.node_models = node_models;
        self
    }
}
