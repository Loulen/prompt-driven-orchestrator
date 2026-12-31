//! The Runs de session behind the Sessions hébergées (ADR-0092): each gesture
//! of an extension on a session is the Runs'.

use std::sync::Arc;

use pdo_extension_api::{HostedConfig, HostedRefusal, OpenSession};
use pdo_kernel::Actor;
use pdo_run::application::ports::SessionRecords;
use pdo_run::Runs;
use pdo_session::application::hosted::{HostedRegistry, HostedRuns};
use pdo_session::application::ports::BoxFuture;
use pdo_session::domain::hosted::HostedRecord;

use crate::ports::Late;

/// The Runs, as the Sessions hébergées reach them.
pub(crate) struct HostedSide {
    pub(crate) runs: Late<Runs>,
}

impl HostedSide {
    fn runs(&self) -> Result<Arc<Runs>, HostedRefusal> {
        self.runs.get().map_err(|e| HostedRefusal::new(503, e))
    }
}

impl HostedRuns for HostedSide {
    fn path_refused(&self) -> Option<String> {
        self.runs.get().ok()?.path_refused()
    }

    fn open<'a>(
        &'a self,
        extension: &'a str,
        actor: &'a Actor,
        open: &'a OpenSession,
    ) -> BoxFuture<'a, Result<String, HostedRefusal>> {
        Box::pin(async move { self.runs()?.open_session(extension, actor, open).await })
    }

    fn relaunch<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        Box::pin(async move { self.runs()?.relaunch_session(run_id, actor).await })
    }

    fn resume<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
        answer: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        Box::pin(async move { self.runs()?.resume_session(run_id, actor, answer).await })
    }

    fn terminate<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        Box::pin(async move { self.runs()?.terminate_session(run_id, Some(actor)).await })
    }

    fn configure<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
        config: &'a HostedConfig,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        Box::pin(async move { self.runs()?.configure_session(run_id, actor, config).await })
    }

    fn zoom<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
        zoom: u16,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        Box::pin(async move { self.runs()?.zoom_session(run_id, actor, zoom).await })
    }

    fn forget<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Result<(), HostedRefusal>> {
        Box::pin(async move { self.runs()?.forget_session(run_id).await })
    }

    fn exited<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            if let Ok(runs) = self.runs() {
                runs.session_exited(run_id).await;
            }
        })
    }

    fn refresh_waits<'a>(&'a self, run_ids: &'a [String]) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            if let Ok(runs) = self.runs() {
                runs.refresh_session_waits(run_ids).await;
            }
        })
    }

    fn knows_harness<'a>(&'a self, name: &'a str) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            match self.runs() {
                Ok(runs) => runs.knows_harness(name).await,
                Err(_) => false,
            }
        })
    }

    /// A freed slot wakes the nodes waiting for one, as stopping a node does.
    fn place_freed(&self) {
        let Ok(runs) = self.runs.get() else {
            return;
        };
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                pdo_run::application::scheduler::node_completion::retry_waiting_nodes(&runs).await
            });
        }
    }
}

/// The records of the sessions, as the Runs that execute them keep them.
pub(crate) struct RecordsOfRuns(pub(crate) Arc<HostedRegistry>);

impl SessionRecords for RecordsOfRuns {
    fn follow(&self, record: HostedRecord, seq: i64) {
        self.0.follow(record, seq);
    }

    fn follow_at_boot(&self, followed: Vec<(HostedRecord, i64)>) {
        self.0.follow_at_boot(followed);
    }

    fn by_id(&self, id: &str) -> Option<HostedRecord> {
        self.0.by_id(id)
    }

    fn forget(&self, id: &str) {
        self.0.forget(id);
    }

    fn all(&self) -> Vec<HostedRecord> {
        self.0.all()
    }
}
