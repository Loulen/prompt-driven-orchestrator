//! The stop of a session a provided Runner declared on coming back
//! (CORE-502, ADR-0050 §2): its pane is frozen first, so the terminal of the
//! Tentative it ran stays readable once it is stopped (CORE-517), as a reap
//! freezes before it kills.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use pdo_extension_api::RunnerId;
use pdo_runner::application::registry::ProvidedRunner;
use pdo_runner::domain::contract::DeclaredSession;
use tracing::{debug, info, warn};

/// Stop a session `runner` declared, there, only if it still runs the
/// declared Tentative: one launched since under its name is never touched.
/// Its pane is frozen under `run_dir` first, when the Run is known here.
pub(super) async fn stop_declared(
    runner: &RunnerId,
    on: &Arc<dyn ProvidedRunner>,
    run_dir: Option<PathBuf>,
    session: DeclaredSession,
    why: &str,
) {
    let name = session.session.clone();
    let on = on.clone();
    let stopped = tokio::task::spawn_blocking(move || {
        freeze_then_stop(
            run_dir.as_deref(),
            &session,
            |dir, run, node, iter| on.freeze_pane(dir, run, node, iter),
            |session| on.stop_declared(session),
        )
    })
    .await;
    match stopped {
        Ok(true) => info!("Runner `{runner}` back: session {name} stopped ({why})"),
        Ok(false) => debug!(
            "Runner `{runner}` back: session {name} not stopped ({why}): gone, or another \
             Tentative runs under its name"
        ),
        Err(e) => warn!("session {name}: not stopped: {e}"),
    }
}

/// Freeze the pane of `session`'s Tentative under `run_dir` (none: the Run is
/// unknown here, nothing to freeze into), then stop it. Whether it was stopped.
fn freeze_then_stop(
    run_dir: Option<&Path>,
    session: &DeclaredSession,
    freeze: impl FnOnce(&Path, &str, &str, i64) -> bool,
    stop: impl FnOnce(&DeclaredSession) -> bool,
) -> bool {
    if let Some(run_dir) = run_dir {
        if !freeze(run_dir, &session.run_id, &session.node_id, session.iter) {
            debug!(
                "session {}: no pane frozen before its stop (already gone)",
                session.session
            );
        }
    }
    stop(session)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    fn declared() -> DeclaredSession {
        DeclaredSession {
            session: "pdo-r1-w-1".into(),
            run_id: "r1".into(),
            node_id: "w".into(),
            iter: 1,
            attempt: Some(1),
        }
    }

    #[test]
    fn a_declared_session_stopped_on_its_runner_coming_back_has_its_pane_frozen_first() {
        let calls = RefCell::new(Vec::new());
        let stopped = freeze_then_stop(
            Some(Path::new("/runs/r1")),
            &declared(),
            |dir, run, node, iter| {
                calls
                    .borrow_mut()
                    .push(format!("freeze {} {run} {node} {iter}", dir.display()));
                true
            },
            |session| {
                calls.borrow_mut().push(format!("stop {}", session.session));
                true
            },
        );
        assert!(stopped);
        assert_eq!(
            calls.into_inner(),
            ["freeze /runs/r1 r1 w 1", "stop pdo-r1-w-1"]
        );
    }

    #[test]
    fn a_declared_session_already_gone_is_still_asked_to_stop() {
        let mut asked = false;
        let stopped = freeze_then_stop(
            Some(Path::new("/runs/r1")),
            &declared(),
            |_, _, _, _| false,
            |_| {
                asked = true;
                false
            },
        );
        assert!(asked);
        assert!(!stopped);
    }

    #[test]
    fn a_session_of_a_run_unknown_here_is_stopped_without_a_freeze() {
        let stopped = freeze_then_stop(
            None,
            &declared(),
            |_, _, _, _| panic!("no Run dir to freeze into"),
            |_| true,
        );
        assert!(stopped);
    }
}
