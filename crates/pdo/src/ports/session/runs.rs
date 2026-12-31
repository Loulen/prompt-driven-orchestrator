//! The Run facts of the declared wait, of a node's pane, and of the run shell.

use pdo_session::application::ports::{
    BoxFuture, NodeInputs, NodePanes, NodeQuestions, NodeWaits, QuestionLookup, RunLookup,
    RunProjects, RunShells, ShellTarget, TerminalGesture,
};
use pdo_session::domain::declared_wait::WaitFacts;
use pdo_session::domain::launch::ContainerExec;
use pdo_session::domain::pane::{PaneTarget, ReattachOutcome};
use pdo_session::domain::set_aside::SetAsideResume;

use pdo_kernel::Place;
use pdo_run::application::gesture;
use pdo_run::application::paths::effective_repo_root;
use pdo_run::application::set_aside::resume::ResumeCause;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::live_session::wait_facts;
use pdo_run::domain::projection::project;
use pdo_run::domain::state::{KeptAnswer, NodeStatus, RunStatus};
use pdo_runner::adapters::embedded::SandboxExec;

use super::RunSide;

impl RunProjects for RunSide {
    fn projects_of_run<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async move {
            match self.runs.get() {
                Ok(runs) => runs.projects_of_run(run_id).await,
                Err(_) => Vec::new(),
            }
        })
    }

    fn shell_place_of_run<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Option<Place>> {
        Box::pin(async move {
            let (_, _, run_state) = self.projected(run_id).await.ok()?;
            Some(if run_state.sandbox.is_off() {
                Place::Machine
            } else {
                Place::Container
            })
        })
    }
}

impl NodeWaits for RunSide {
    fn wait_facts<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
    ) -> BoxFuture<'a, Result<Option<WaitFacts>, String>> {
        Box::pin(async move {
            let events = self.events(run_id).await.map_err(|e| e.to_string())?;
            Ok(project(&events).map(|run| wait_facts(&run, node_id)))
        })
    }

    fn background_work_open<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
    ) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            match self.runs.get() {
                Ok(runs) => {
                    pdo_run::application::node::transcript::background_work_open(
                        &runs, run_id, node_id, iter,
                    )
                    .await
                }
                Err(_) => false,
            }
        })
    }

    fn record_awaiting<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
        payload: serde_json::Value,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(self.record(run_id, node_id, iter, EventKind::NodeAwaitingUser, payload))
    }

    fn record_resumed<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
        payload: serde_json::Value,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(self.record(run_id, node_id, iter, EventKind::NodeResumed, payload))
    }

    fn record_terminal_gesture<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
        gesture: TerminalGesture,
        payload: serde_json::Value,
    ) -> BoxFuture<'a, Result<(), String>> {
        let kind = match gesture {
            TerminalGesture::TakenOver => EventKind::NodeTakenOver,
            TerminalGesture::Typed => EventKind::NodeTyped,
        };
        Box::pin(self.record(run_id, node_id, iter, kind, payload))
    }

    fn hold_turn<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Box<dyn Send + 'static>> {
        Box::pin(async move {
            let turn = pdo_run::application::set_aside::turn_of(run_id);
            Box::new(turn.lock_owned().await) as Box<dyn Send>
        })
    }

    fn resume_set_aside<'a>(
        &'a self,
        actor: &'a pdo_kernel::Actor,
        run_id: &'a str,
        node_id: &'a str,
        iter: Option<i64>,
        text: &'a str,
        source: &'a str,
    ) -> BoxFuture<'a, Result<Option<SetAsideResume>, String>> {
        Box::pin(async move {
            let runs = self.runs.get()?;
            let events = self.events(run_id).await.map_err(|e| e.to_string())?;
            let Some(run) = project(&events) else {
                return Ok(None);
            };
            let asked = |node: &&pdo_run::domain::state::NodeState| {
                node.set_aside && iter.is_none_or(|iter| iter == node.iter)
            };
            let Some(node) = run.nodes.get(node_id).filter(asked) else {
                return Ok(None);
            };
            let answer = KeptAnswer {
                node_id: node_id.to_string(),
                iter: node.iter,
                text: text.to_string(),
            };
            let cause = ResumeCause::Answer {
                source: source.to_string(),
                answer,
            };
            let asked = gesture::by(actor, run_id, runs.ask_resume(run_id, cause)).await?;
            Ok(asked.map(|resumption| SetAsideResume {
                iter: node.iter,
                phase: serde_json::to_value(resumption.phase)
                    .ok()
                    .and_then(|v| v.as_str().map(String::from))
                    .unwrap_or_default(),
                runner_name: resumption.runner_name,
                refusal: resumption.refusal,
            }))
        })
    }
}

impl NodeQuestions for RunSide {
    fn last_question<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
    ) -> BoxFuture<'a, Result<QuestionLookup, String>> {
        Box::pin(async move {
            let runs = self.runs.get()?;
            let found =
                pdo_run::application::node::transcript::last_question(&runs, run_id, node_id, iter)
                    .await?;
            Ok(match found {
                None => QuestionLookup::NoTranscript,
                Some((harness, last)) => QuestionLookup::Read { harness, last },
            })
        })
    }
}

impl NodeInputs for RunSide {
    /// The profile of the harness the node was frozen on at spawn (the
    /// `claude` floor when it named none), resolved against the descriptor
    /// file: a harness declared on disk may carry one.
    fn input_profile<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
    ) -> BoxFuture<'a, Option<pdo_harness::registry::InputProfile>> {
        Box::pin(async move {
            let (runs, _, run_state) = self.projected(run_id).await.ok()?;
            let harness = run_state
                .nodes
                .get(node_id)?
                .harness
                .clone()
                .unwrap_or_else(|| pdo_harness::registry::CLAUDE.to_string());
            let home_root = runs
                .runner()
                .home_roots()
                .map(|(home, _)| home)
                .unwrap_or_default();
            pdo_harness::adapters::descriptor_file::load(&home_root)
                .resolve(&harness)?
                .input
                .map(|input| *input)
        })
    }
}

impl NodePanes for RunSide {
    fn pane_target<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
    ) -> BoxFuture<'a, Result<Option<PaneTarget>, RunLookup>> {
        Box::pin(async move {
            let (runs, _, run_state) = self.projected(run_id).await?;
            let Some(node) = run_state.nodes.get(node_id) else {
                return Ok(None);
            };
            let iteration = node.iterations.iter().find(|i| i.iter == iter);
            // ADR-0133: a node set aside shows its last screen, as an
            // interrupted one: reading its pane never resumes it.
            let interrupted = iteration.is_some_and(|i| i.status.is_interrupted())
                || (node.iter == iter && (node.status.is_interrupted() || node.set_aside));
            let terminal = iteration.is_some_and(|i| {
                matches!(
                    i.status,
                    NodeStatus::Completed
                        | NodeStatus::Skipped
                        | NodeStatus::Failed
                        | NodeStatus::Stopped
                        | NodeStatus::Stale
                )
            });
            Ok(Some(PaneTarget {
                latest_iter: node.iter == iter,
                terminal,
                pending: node.status == NodeStatus::Pending,
                interrupted,
                run_dir: pdo_run::application::paths::run_dir(&runs, &run_state),
            }))
        })
    }

    fn reattach<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
        session: &'a str,
    ) -> BoxFuture<'a, ReattachOutcome> {
        Box::pin(async move {
            let (runs, events, run_state) = match self.projected(run_id).await {
                Ok(p) => p,
                Err(RunLookup::NotFound) => {
                    return ReattachOutcome::TraceRefused {
                        error: format!("run {run_id} not found"),
                    }
                }
                Err(RunLookup::Storage(error)) => return ReattachOutcome::TraceRefused { error },
            };
            let repo_root = effective_repo_root(&runs, &run_state);
            pdo_run::application::node::reattach::reattach_node_session(
                &runs,
                &events,
                &run_state,
                &repo_root,
                run_id,
                node_id,
                iter,
                session,
                None,
                pdo_run::application::node::reattach::Reentry::SameTentative,
                None,
                None,
            )
            .await
        })
    }
}

impl RunShells for RunSide {
    fn shell_target<'a>(
        &'a self,
        run_id: &'a str,
    ) -> BoxFuture<'a, Result<ShellTarget, RunLookup>> {
        Box::pin(async move {
            let (runs, _, run_state) = self.projected(run_id).await?;
            let worktree = pdo_run::application::paths::run_worktree(&runs, &run_state);
            let eligible = run_state.status.is_terminal()
                && run_state.status != RunStatus::Archived
                && worktree.exists();
            let sandbox = (!run_state.sandbox.is_off()).then(|| {
                // A run shell runs bash, not a harness tail: no staging-set env
                // to forward.
                Box::new(SandboxExec::new(
                    self.docker_cmd_override.as_deref(),
                    run_id,
                    &pdo_session::domain::names::shell_session_name(run_id),
                    &worktree,
                    &[],
                )) as Box<dyn ContainerExec>
            });
            Ok(ShellTarget {
                eligible,
                worktree,
                sandbox,
            })
        })
    }

    fn ensure_sandbox_ready<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let (runs, _, run_state) =
                self.projected(run_id).await.map_err(|e| format!("{e:?}"))?;
            pdo_run::application::sandbox::prepare(&runs, &run_state, false)
                .await
                .map_err(|e| format!("{e:#}"))
        })
    }
}
