//! Runners an extension provides (API 0.41): the seam through which the core
//! runs a Run somewhere other than inside the daemon.
//!
//! The decision side of a Run (its scheduler, its event log) stays in the
//! daemon; its execution (the sessions, the worktrees) goes through the runner
//! contract. The core implements both ends of that contract: the daemon's end,
//! and the `pdo runner` mode of the binary, which runs in another process (on
//! another machine, in a container). An extension provides what lies between
//! them:
//!
//! - in the daemon, a [`RunnerProvider`]: it answers the **Affectation** of a
//!   Run ([`Assignment`]) and opens a [`FrameLink`] to a Runner it named;
//!   since API 0.46 it may also have the Run **wait** for a place
//!   ([`Assignment::Wait`]) or **refuse** it ([`Assignment::Refused`]),
//!   knowing the harness the Run runs on ([`AssignmentRequest::harness`])
//!   and, since API 0.47, every harness its nodes can launch
//!   ([`AssignmentRequest::harnesses`]), since API 0.51 with the nodes that
//!   run on each harness but the Run's ([`AssignmentRequest::harness_nodes`]);
//! - in the `pdo runner` process, the outbound [`FrameLink`] of
//!   [`Extension::runner_transport`](crate::Extension::runner_transport).
//!
//! Each end hands the frames it receives to a [`FrameSink`]. The extension
//! carries [`RunnerFrame`]s and **never interprets them**: their body is the
//! core's own message, versioned by [`RunnerFrame::protocol`]. A frame that
//! does not arrive is the core's business (it resends what must arrive).
//!
//! A Runner the provider declares lost ([`Host::runner_lost`](crate::Host::runner_lost))
//! interrupts every live node of the Runs assigned to it; their relaunch asks
//! for a new Affectation.
//!
//! A **Run en attente** (API 0.46) is created (its journal, its branch, its
//! mirror worktree) but nothing of it starts: no node, no Pipeline Manager.
//! When the provider signals that a place may have freed
//! ([`Host::runner_place_freed`](crate::Host::runner_place_freed)), the core
//! asks again for the Affectation of the waiting Runs, oldest first, up to the
//! first one that still waits. A provider that never answers `Wait` nor
//! `Refused` behaves as before.
//!
//! A Runner **drains** (ADR-0133, [`DrainRequest`](crate::DrainRequest)) on its stop signal or
//! when its provider asks ([`Host::drain_runner`](crate::Host::drain_runner)):
//! its Runs are set aside, a node at work cut at the deadline and resumed
//! elsewhere; the provider hears it ([`RunnerProvider::runner_draining`],
//! [`RunnerProvider::runner_drained`]).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{Actor, AssignmentRefusal, AssignmentRequest, FrameLink, FrameSink};

/// How a provider names one of its Runners. Opaque to the core, which only
/// hands it back ([`RunnerProvider::open_link`]) and records it on the Run.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RunnerId(pub String);

impl RunnerId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for RunnerId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Where a Run runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assignment {
    /// On the Runner embedded in the daemon, as without any extension.
    Embedded,
    /// On one of the provider's Runners.
    Runner(RunnerId),
    /// Nowhere yet (API 0.46): every Runner that could carry the Run is full
    /// or away. At its creation, the Run is created and waits; its
    /// Affectation is asked again, in order of creation, after
    /// [`Host::runner_place_freed`](crate::Host::runner_place_freed). The
    /// provider reserves nothing for it. A new Run is asked at its creation
    /// whatever waits: to keep the order of creation, answer `Wait` to new
    /// Runs while some still wait. Ignored for a sandboxed Run, which
    /// stays on the embedded Runner, and on a relaunch after a loss, which
    /// is refused for now (the node can be relaunched again later).
    Wait,
    /// Nowhere, ever (API 0.46): no Runner can carry the Run. At its
    /// creation, the Run is not created: the caller gets the refusal (`409`,
    /// its reason and its remedy). A waiting Run refused later fails with
    /// that reason. Ignored for a sandboxed Run, unless the refusal says it
    /// holds for it ([`AssignmentRefusal::sandboxed_too`]).
    Refused(AssignmentRefusal),
}

/// The Runners an extension provides, in the daemon.
pub trait RunnerProvider: Send + Sync {
    /// Where the Run of `request` runs. Called once when a Run is created
    /// (after its target and sandbox are frozen, before anything of it is
    /// executed), once per relaunch after its Runner was lost, once per
    /// Reprise of a Run set aside ([`AssignmentRequest::previous_runner`]),
    /// and again for a Run that waits ([`AssignmentRequest::waiting`]) each time the core
    /// walks the waiting Runs. Asked again, as at the creation, when the daemon
    /// stopped before it recorded the answer and the Run's first Node had not
    /// started. Keep it quick: it is on the creation's path.
    /// A panic is [`Assignment::Embedded`].
    fn assign(&self, request: &AssignmentRequest) -> Assignment;

    /// Where the Run of `request` would run if it were asked now (contract
    /// 1.18), for a Run that does not exist and may never: reserve nothing,
    /// record nothing. Asked when the support agent's window opens and when
    /// its person changes the harness, so that a refusal is read before a
    /// question is written. Keep it quick. By default, what
    /// [`assign`](Self::assign) answers, [forgotten](Self::forget) at once. A
    /// panic is [`Assignment::Embedded`].
    fn would_assign(&self, request: &AssignmentRequest) -> Assignment {
        let answer = self.assign(request);
        if !matches!(answer, Assignment::Embedded) {
            self.forget(&request.run_id);
        }
        answer
    }

    /// How people read `runner`: the name the core shows wherever it names
    /// it (the Run's Info, a refused creation, a node's cause). Asked with
    /// each Affectation to `runner` and recorded with it. Its id by default.
    fn runner_name(&self, runner: &RunnerId) -> String {
        runner.to_string()
    }

    /// Open a link to `runner`: frames for the Runner go through the returned
    /// [`FrameLink`], frames from it to `inbound`. Called at the first command
    /// for a Run assigned to `runner` and again after the link closed. `Err`
    /// names why the Runner cannot be reached.
    fn open_link(
        &self,
        runner: &RunnerId,
        inbound: Arc<dyn FrameSink>,
    ) -> Result<Box<dyn FrameLink>, String>;

    /// The core forgot the Affectation of `run_id` it got from
    /// [`assign`](Self::assign): the creation of the Run (or its relaunch on
    /// a new Runner) failed after it, or the core did not keep the Runner
    /// named (a sandboxed Run, a repository it cannot host, a Runner it
    /// cannot reach), and nothing of the Run runs on that Runner; or the Run
    /// was set aside (ADR-0133): its sessions stopped, it gives its place
    /// back until its Reprise asks [`assign`](Self::assign) again; or the Run
    /// holds no place ([`AssignmentRequest::holds_no_place`]) and was told to
    /// wait. Free what
    /// the provider reserved for it (a place on the Runner). Called at most
    /// once per Affectation, never for an [`Assignment::Embedded`] answer.
    /// Nothing by default.
    fn forget(&self, _run_id: &str) {}

    /// Why `run_id`, which waits for a place ([`Assignment::Wait`]), waits,
    /// as `reader` reads it (`None`: nobody known): the core shows it where
    /// the Run was created (`POST /runs`, `pdo run create`), under its place
    /// in line, and on the Run itself while it waits (`GET /runs/{id}`,
    /// contract 1.10). Asked once the Run is created and waits, then at each
    /// read of the Run. Keep it quick: it is on the creation's path. `None` by
    /// default: the Run waits for a place, nothing more to say.
    fn wait_reason(&self, _run_id: &str, _reader: Option<&Actor>) -> Option<crate::WaitReason> {
        None
    }

    /// Why no Runner gives a Sandbox now, the embedded one included (contract
    /// 1.10): the core then refuses a Run whose creation asks for one, before
    /// [`assign`](Self::assign), and says where the choice comes from (the
    /// Run, its Trigger, the default of the instance); New Run says it under
    /// its Sandbox. A clause that ends « This Run asks for a Sandbox (full),
    /// and … », without its full stop (« no Runner here gives one »). A Run
    /// already there is untouched. Asked at each creation and with every
    /// `GET /settings`: keep it quick, from memory. `None` by default (and on
    /// a panic): the embedded Runner gives one.
    fn no_sandbox(&self) -> Option<String> {
        None
    }

    /// Whether the embedded Runner takes Runs (contract 1.10). `false`: the
    /// core no longer keeps a Run there by itself, for want of a provided
    /// Runner: a Run the Runner named cannot host (its repository, or its pdo
    /// too old for a Run without one) is refused with its reason. Only an explicit
    /// [`Assignment::Embedded`] sends a Run there. A Run already there is
    /// untouched. Keep it quick, from memory. `true` by default; a panic
    /// counts as `false`.
    fn embedded_takes_runs(&self) -> bool {
        true
    }

    /// `runner` drains (ADR-0133): on its own stop signal, or because the
    /// provider asked ([`Host::drain_runner`](crate::Host::drain_runner)).
    /// Its Runs are being set aside; a node at work is cut at
    /// [`RunnerDrain::deadline`](crate::RunnerDrain::deadline). Until it is
    /// drained, the core places no Run there (an Affectation to it waits).
    /// Called once per Drain, before any Run leaves. Nothing by default.
    fn runner_draining(&self, _runner: &RunnerId, _drain: &crate::RunnerDrain) {}

    /// `runner` is drained (ADR-0133): every Run left it, or stays with its
    /// reason ([`DrainReport::stayed`](crate::DrainReport::stayed)). One
    /// drained on its stop signal stops now. Nothing by default.
    fn runner_drained(&self, _runner: &RunnerId, _report: &crate::DrainReport) {}

    /// The Drain of `runner` on its stop signal is lifted (ADR-0133): you
    /// named it in an Affectation and a new process of it (a new Instance)
    /// answered, so the core places Runs there again and asks the waiting
    /// Runs again. A Drain you asked
    /// ([`Host::drain_runner`](crate::Host::drain_runner)) is never lifted by
    /// a link: whether the Runner takes Runs after it stays your decision.
    /// Nothing by default.
    fn runner_drain_lifted(&self, _runner: &RunnerId) {}

    /// The Capacité of its Runners ([`RunnerCapacity`](crate::RunnerCapacity)): the status bar
    /// shows it instead of the sessions of the daemon's machine. Read with every `GET /sessions`
    /// (a page's poll, a Run's event): keep it quick, from memory. Signal a change with
    /// [`Host::runner_capacity_changed`](crate::Host::runner_capacity_changed). `None` by default
    /// (and on a panic): the status bar shows the sessions.
    fn capacity(&self) -> Option<crate::RunnerCapacity> {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::PipelineNode;

    #[test]
    fn a_provider_naming_nothing_shows_the_runners_id() {
        struct Unnamed;
        impl RunnerProvider for Unnamed {
            fn assign(&self, _request: &AssignmentRequest) -> Assignment {
                Assignment::Embedded
            }
            fn open_link(
                &self,
                _runner: &RunnerId,
                _inbound: Arc<dyn FrameSink>,
            ) -> Result<Box<dyn FrameLink>, String> {
                Err("none".into())
            }
        }
        assert_eq!(
            Unnamed.runner_name(&RunnerId::new("8f1c-uuid")),
            "8f1c-uuid"
        );
    }

    #[test]
    fn a_provider_asked_where_a_run_would_go_reserves_nothing() {
        #[derive(Default)]
        struct Counting(std::sync::Mutex<Vec<String>>);
        impl RunnerProvider for Counting {
            fn assign(&self, request: &AssignmentRequest) -> Assignment {
                self.0
                    .lock()
                    .unwrap()
                    .push(format!("assign {}", request.run_id));
                match request.run_id.as_str() {
                    "stays" => Assignment::Embedded,
                    _ => Assignment::Runner(RunnerId::new("a")),
                }
            }
            fn open_link(
                &self,
                _runner: &RunnerId,
                _inbound: Arc<dyn FrameSink>,
            ) -> Result<Box<dyn FrameLink>, String> {
                Err("none".into())
            }
            fn forget(&self, run_id: &str) {
                self.0.lock().unwrap().push(format!("forget {run_id}"));
            }
        }
        let provider = Counting::default();
        assert_eq!(
            provider.would_assign(&AssignmentRequest::new("goes")),
            Assignment::Runner(RunnerId::new("a"))
        );
        provider.would_assign(&AssignmentRequest::new("stays"));
        assert_eq!(
            *provider.0.lock().unwrap(),
            ["assign goes", "forget goes", "assign stays"]
        );
    }

    #[test]
    fn a_refusal_carries_its_code_its_reason_and_its_remedy() {
        let refusal = AssignmentRefusal::new("no_runner", "nobody carries it")
            .with_remedy("install it on a Runner");
        assert_eq!(refusal.code, "no_runner");
        assert_eq!(refusal.reason, "nobody carries it");
        assert_eq!(refusal.remedy.as_deref(), Some("install it on a Runner"));
        assert!(AssignmentRequest::new("r").waiting(true).waiting);
    }

    #[test]
    fn an_assignment_request_says_what_it_relaunches() {
        let request = AssignmentRequest::new("r1")
            .sandboxed(true)
            .relaunching(Some(RunnerId::new("lost")));
        assert!(request.sandboxed);
        assert_eq!(request.relaunch_of.unwrap().as_str(), "lost");
    }

    #[test]
    fn an_assignment_request_names_every_harness_the_run_launches() {
        assert!(AssignmentRequest::new("r1").harnesses.is_empty());
        let request = AssignmentRequest::new("r1")
            .on_harness("claude")
            .launching(["claude", "opencode"]);
        assert_eq!(request.harness.as_deref(), Some("claude"));
        assert_eq!(request.harnesses, ["claude", "opencode"]);
        assert!(request.harness_nodes.is_empty());
    }

    #[test]
    fn an_assignment_request_names_the_nodes_of_each_other_harness() {
        let nodes = BTreeMap::from([(
            "opencode".to_string(),
            vec![
                PipelineNode::new("review").named("Reviewer"),
                PipelineNode::new("fix"),
            ],
        )]);
        let request = AssignmentRequest::new("r1")
            .on_harness("claude")
            .launching(["claude", "opencode"])
            .with_harness_nodes(nodes);
        let labels: Vec<&str> = request.harness_nodes["opencode"]
            .iter()
            .map(PipelineNode::label)
            .collect();
        assert_eq!(labels, ["Reviewer", "fix"]);
        assert_eq!(
            serde_json::to_value(&request.harness_nodes["opencode"]).unwrap(),
            serde_json::json!([{ "id": "review", "name": "Reviewer" }, { "id": "fix" }])
        );
    }
}
