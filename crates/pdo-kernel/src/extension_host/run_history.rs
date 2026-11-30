//! The port through which an extension's [`Host`](pdo_extension_api::Host)
//! reads the history of the Runs (MT-3): the Runs of a period, the events of
//! a Run, the Messages de pilotage of its NodeRuns.

use pdo_extension_api::{Actor, RunEventsRead, RunPeriod, RunSteeringRead, RunsRead};

use super::Extensions;

/// What reads the history of the Runs for the extensions (a port: the stats
/// context in the daemon, which applies the absorptions and reads the
/// transcripts as Stats does). Each read asks `run` × `read` for `actor`.
pub trait RunHistory: Send + Sync {
    /// The Runs started in `period` that `actor` may read, oldest first.
    fn runs(&self, actor: &Actor, period: RunPeriod) -> RunsRead;

    /// Every event of `run_id`, in append order; `404` for a Run unknown or
    /// unreadable by `actor`.
    fn run_events(&self, actor: &Actor, run_id: &str) -> RunEventsRead;

    /// The Messages de pilotage of each agent attempt of `run_id`; `404` for a
    /// Run unknown or unreadable by `actor`.
    fn run_steering(&self, actor: &Actor, run_id: &str) -> RunSteeringRead;
}

impl Extensions {
    /// Plug in what reads the history of the Runs for the extensions'
    /// [`Host`](pdo_extension_api::Host), once the daemon wired its contexts.
    /// Until then, every read answers `503`.
    pub fn serve_run_history(&self, history: std::sync::Arc<dyn RunHistory>) {
        if self.registry.run_history.set(history).is_err() {
            tracing::warn!("the history of the Runs was plugged twice; the second is ignored");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdo_extension_api::{
        Extension, HistoricRun, HistoryUnread, Manifest, NodeSteering, RunEvent,
    };
    use std::sync::Arc;

    struct Quiet;
    impl Extension for Quiet {
        fn manifest(&self) -> Manifest {
            Manifest::new("quiet", "Quiet", "0.0.0")
        }
    }

    /// One Run, `r1`, readable by the local operator alone.
    struct OneRun;
    impl RunHistory for OneRun {
        fn runs(&self, actor: &Actor, period: RunPeriod) -> RunsRead {
            let runs: Vec<HistoricRun> = match actor {
                Actor::LocalOperator => vec![HistoricRun::new("r1", period.from, "p", "P")
                    .of_version(Some(3))
                    .in_status("completed", false)],
                _ => Vec::new(),
            };
            Box::pin(std::future::ready(Ok(runs)))
        }
        fn run_events(&self, actor: &Actor, run_id: &str) -> RunEventsRead {
            let answer = match (actor, run_id) {
                (Actor::LocalOperator, "r1") => Ok(vec![RunEvent::new("r1", "t", "run_started")]),
                _ => Err(HistoryUnread::not_found(run_id)),
            };
            Box::pin(std::future::ready(answer))
        }
        fn run_steering(&self, actor: &Actor, run_id: &str) -> RunSteeringRead {
            let answer = match (actor, run_id) {
                (Actor::LocalOperator, "r1") => Ok(vec![NodeSteering::read("n", 1, "claude", 2)]),
                _ => Err(HistoryUnread::not_found(run_id)),
            };
            Box::pin(std::future::ready(answer))
        }
    }

    #[tokio::test]
    async fn a_host_reads_the_history_once_the_daemon_plugs_it() {
        let extensions = Extensions::register(vec![Box::new(Quiet)]).unwrap();
        let host = extensions.host_of("quiet");
        let me = Actor::LocalOperator;
        let period = || RunPeriod::new("2026-11-01T00:00:00Z", "2026-12-01T00:00:00Z");
        assert_eq!(host.runs(&me, period()).await.unwrap_err().status, 503);
        assert_eq!(host.run_events(&me, "r1").await.unwrap_err().status, 503);
        assert_eq!(host.run_steering(&me, "r1").await.unwrap_err().status, 503);

        extensions.serve_run_history(Arc::new(OneRun));
        let runs = host.runs(&me, period()).await.unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].pipeline_version, Some(3));
        let other = Actor::Identified {
            namespace: "test".into(),
            id: "bob".into(),
        };
        assert!(host.runs(&other, period()).await.unwrap().is_empty());
        assert_eq!(
            host.run_events(&me, "r1").await.unwrap()[0].kind,
            "run_started"
        );
        assert_eq!(host.run_events(&other, "r1").await.unwrap_err().status, 404);
        assert_eq!(
            host.run_steering(&me, "r1").await.unwrap()[0].messages,
            Some(2)
        );
        assert_eq!(host.run_steering(&me, "r2").await.unwrap_err().status, 404);
    }
}
