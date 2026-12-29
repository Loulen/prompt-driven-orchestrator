//! The watch of the harness dialogs (CORE-400): a Tentative that starts is
//! watched while its harness may show a dialog only a person can answer
//! ([`pdo_harness::probes::blocking_dialog`]); its terminal, captured through
//! its Runner (embedded or provided), is read every [`DIALOG_TICK`]. A dialog
//! on screen declares the wait (cause `harness_dialog`); the dialog gone from
//! it lifts the wait. The core never answers in the person's place.
//!
//! A transition of the daemon, never authorized (D10). The watch lives in
//! memory: after a restart, the liveness sweep watches again the nodes still
//! starting ([`DialogWatch::watch_starting`]) and adopts those waiting on a
//! dialog ([`DialogWatch::adopt`]), so their wait still lifts.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use pdo_runner::AttemptKey;
use tracing::{info, warn};

use crate::application::events::{append_event, load_events};
use crate::domain::event::{Event, EventKind};
use crate::domain::harness_dialog::{
    awaiting_payload, dialog_facts, next_step, DialogStep, SOURCE_DIALOG_ANSWERED,
};
use crate::domain::projection;
use crate::domain::state::{NodeStatus, RunState, AWAITING_CAUSE_HARNESS_DIALOG};
use crate::Runs;

/// How often the watched terminals are read: the wait shows within seconds.
pub const DIALOG_TICK: Duration = Duration::from_secs(2);

/// How long after its start a Tentative is watched for a dialog: a harness
/// shows its dialogs before it takes its prompt.
pub const STARTING_WINDOW: Duration = Duration::from_secs(180);

/// How often the log of a node is read while its dialog stays on screen after
/// the wait was declared: only an answer typed in the terminal (or a node that
/// moved on) can change anything then, and the dialog leaving the screen is
/// seen without it.
const DECLARED_LOG_PERIOD: Duration = Duration::from_secs(30);

/// One watched Tentative.
#[derive(Debug, Clone)]
struct Watched {
    key: AttemptKey,
    harness: String,
    since: Instant,
    /// This watch declared (or adopted) a wait: its lift is to be seen.
    declared: bool,
    /// When the watch last read the Run's log for this Tentative.
    read_at: Option<Instant>,
}

impl Watched {
    fn new(key: AttemptKey, harness: &str, since: Instant, declared: bool) -> Self {
        Self {
            key,
            harness: harness.to_string(),
            since,
            declared,
            read_at: None,
        }
    }
}

/// The Tentatives watched for a dialog, by session name.
#[derive(Debug, Default)]
pub struct DialogWatch {
    watched: Mutex<HashMap<String, Watched>>,
}

impl Runs {
    /// The Tentatives watched for their harness's dialog (CORE-400).
    pub fn dialog_watch(&self) -> &DialogWatch {
        &self.dialog_watch
    }
}

impl DialogWatch {
    /// Watch the Tentative `key`, just launched in `session` with `harness`.
    /// A harness with no dialog to watch for is not watched.
    pub fn watch(&self, key: AttemptKey, session: &str, harness: &str) {
        if !pdo_harness::probes::has_blocking_dialogs(harness) {
            return;
        }
        self.lock().insert(
            session.to_string(),
            Watched::new(key, harness, Instant::now(), false),
        );
    }

    /// Watch a running Tentative started `age` ago that the watch does not
    /// know (a restart of the daemon), while it is still starting.
    pub fn watch_starting(&self, key: AttemptKey, session: &str, harness: &str, age: Duration) {
        if age >= STARTING_WINDOW || !pdo_harness::probes::has_blocking_dialogs(harness) {
            return;
        }
        let since = Instant::now().checked_sub(age).unwrap_or_else(Instant::now);
        self.lock()
            .entry(session.to_string())
            .or_insert_with(|| Watched::new(key, harness, since, false));
    }

    /// Watch again a Tentative found waiting on a dialog its watch forgot (a
    /// restart of the daemon), past its starting window: only its lift is
    /// left to see.
    pub fn adopt(&self, key: AttemptKey, session: &str, harness: &str) {
        let mut watched = self.lock();
        if watched.contains_key(session) {
            return;
        }
        let since = Instant::now()
            .checked_sub(STARTING_WINDOW)
            .unwrap_or_else(Instant::now);
        watched.insert(session.to_string(), Watched::new(key, harness, since, true));
    }

    /// Whether `session` is watched.
    pub fn watches(&self, session: &str) -> bool {
        self.lock().contains_key(session)
    }

    fn snapshot(&self) -> Vec<(String, Watched)> {
        self.lock()
            .iter()
            .map(|(s, w)| (s.clone(), w.clone()))
            .collect()
    }

    fn declared(&self, session: &str) {
        if let Some(watched) = self.lock().get_mut(session) {
            watched.declared = true;
        }
    }

    fn read(&self, session: &str) {
        if let Some(watched) = self.lock().get_mut(session) {
            watched.read_at = Some(Instant::now());
        }
    }

    fn forget(&self, session: &str) {
        self.lock().remove(session);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Watched>> {
        self.watched.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What the watch forgot in a restart of the daemon, seen by the liveness
/// sweep on the Tentative `key` of `run`: a node still starting is watched
/// again; one waiting on its harness's dialog is adopted, its lift is seen.
/// The latest lap only, read on its own row: the node may read `interrupted`
/// for another item of its collection.
pub(crate) fn rewatch(
    watch: &DialogWatch,
    events: &[Event],
    run: &RunState,
    key: AttemptKey,
    session: &str,
    harness: &str,
    now: SystemTime,
) {
    let Some(node) = run.nodes.get(&key.node_id) else {
        return;
    };
    if node.iter != key.iter {
        return;
    }
    match node.lap_status(key.iter) {
        Some(NodeStatus::Running) => {
            if let Some(age) = started_ago(events, &key.node_id, key.iter, now) {
                watch.watch_starting(key, session, harness, age);
            }
        }
        Some(NodeStatus::AwaitingUser)
            if node
                .awaiting
                .as_ref()
                .is_some_and(|a| a.cause == AWAITING_CAUSE_HARNESS_DIALOG) =>
        {
            watch.adopt(key, session, harness);
        }
        _ => {}
    }
}

/// How long ago `(node_id, iter)` last started, by its `NodeStarted`.
fn started_ago(events: &[Event], node_id: &str, iter: i64, now: SystemTime) -> Option<Duration> {
    let started = events.iter().rev().find(|e| {
        e.kind == EventKind::NodeStarted
            && e.node_id.as_deref() == Some(node_id)
            && e.iter == Some(iter)
    })?;
    let at: SystemTime = chrono::DateTime::parse_from_rfc3339(&started.ts)
        .ok()?
        .with_timezone(&chrono::Utc)
        .into();
    now.duration_since(at).ok()
}

/// One pass over the watched Tentatives.
pub async fn watch_dialogs(runs: &Runs) {
    for (session, watched) in runs.dialog_watch().snapshot() {
        watch_one(runs, &session, &watched).await;
    }
}

async fn watch_one(runs: &Runs, session: &str, watched: &Watched) {
    let watch = runs.dialog_watch();
    let sessions = runs.runner();
    // A dead session is the liveness sweep's (CORE-399): « 2 » exits the harness.
    if !sessions.session_alive(session) {
        watch.forget(session);
        return;
    }
    // A capture that failed (a relay hiccup) says nothing: never a lift.
    let Some(pane) = sessions.capture(session) else {
        return;
    };
    let shown = pdo_harness::probes::blocking_dialog(&watched.harness, &pane);
    let starting = watched.since.elapsed() < STARTING_WINDOW;
    // Nothing on screen, nothing declared, still starting: the log has nothing
    // to say yet, it is not read.
    if shown.is_none() && !watched.declared && starting {
        return;
    }
    // The wait is declared and its dialog still on screen: the log is read
    // now and then only, for an answer typed in the terminal.
    if shown.is_some()
        && watched.declared
        && watched
            .read_at
            .is_some_and(|at| at.elapsed() < DECLARED_LOG_PERIOD)
    {
        return;
    }
    watch.read(session);
    let key = &watched.key;
    let events = match load_events(runs, &key.run_id).await {
        Ok(events) => events,
        Err(e) => {
            warn!("{key}: the dialog watch could not read its Run's log: {e}");
            return;
        }
    };
    let Some(run) = projection::project(&events) else {
        watch.forget(session);
        return;
    };
    let facts = dialog_facts(&events, &run, &key.node_id, key.iter, key.attempt);
    match next_step(&facts, shown, starting) {
        DialogStep::Keep => {}
        DialogStep::Done => watch.forget(session),
        DialogStep::Declare(dialog) => {
            let event = node_event(key, EventKind::NodeAwaitingUser, awaiting_payload(dialog));
            match append_event(runs, &event).await {
                Ok(()) => {
                    watch.declared(session);
                    info!(
                        "{key}: its harness asks « {} »: awaiting the user",
                        dialog.id
                    );
                }
                Err(e) => warn!("{key}: the wait on its harness's dialog was not declared: {e}"),
            }
        }
        DialogStep::Lift => {
            let payload = serde_json::json!({ "source": SOURCE_DIALOG_ANSWERED });
            match append_event(runs, &node_event(key, EventKind::NodeResumed, payload)).await {
                Ok(()) => {
                    info!("{key}: its harness's dialog is answered: resumed");
                    watch.forget(session);
                }
                Err(e) => warn!("{key}: the answered dialog did not lift the wait: {e}"),
            }
        }
    }
}

fn node_event(key: &AttemptKey, kind: EventKind, payload: serde_json::Value) -> Event {
    Event {
        id: None,
        run_id: key.run_id.clone(),
        ts: pdo_kernel::clock::now_iso(),
        kind,
        node_id: Some(key.node_id.clone()),
        iter: Some(key.iter),
        payload: Some(payload),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_harness_with_dialogs_is_watched_and_an_adoption_keeps_a_watch() {
        let watch = DialogWatch::default();
        watch.watch(AttemptKey::new("r", "n", 1, 1), "s-pi", "pi");
        assert!(!watch.watches("s-pi"));
        watch.watch(AttemptKey::new("r", "n", 1, 1), "s", "claude");
        assert!(watch.watches("s"));
        let fresh = watch.snapshot()[0].1.since;
        watch.adopt(AttemptKey::new("r", "n", 1, 1), "s", "claude");
        assert_eq!(watch.snapshot()[0].1.since, fresh);
        assert!(!watch.snapshot()[0].1.declared);
        watch.forget("s");
        watch.adopt(AttemptKey::new("r", "n", 1, 1), "s", "claude");
        let adopted = &watch.snapshot()[0].1;
        assert!(adopted.since.elapsed() >= STARTING_WINDOW);
        assert!(adopted.declared);
        // A Tentative found running after a restart: watched while starting.
        watch.watch_starting(
            AttemptKey::new("r", "m", 1, 1),
            "late",
            "claude",
            STARTING_WINDOW,
        );
        assert!(!watch.watches("late"));
        watch.watch_starting(
            AttemptKey::new("r", "m", 1, 1),
            "young",
            "claude",
            Duration::from_secs(5),
        );
        assert!(watch.watches("young"));
    }
}
