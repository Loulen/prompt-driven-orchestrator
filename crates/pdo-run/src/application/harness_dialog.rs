//! The watch of the harness dialogs (CORE-400, CORE-553): a Tentative whose
//! harness may show a dialog only a person can answer
//! ([`pdo_harness::probes::blocking_dialog`]) is watched as long as its session
//! lives; its terminal, captured through its Runner (embedded or provided), is
//! read every [`DIALOG_TICK`] while it starts or shows one, every
//! [`QUIET_PERIOD`] otherwise. A dialog on screen declares the wait (cause
//! `harness_dialog`); the dialog gone from it lifts the wait. The core never
//! answers in the person's place.
//!
//! A transition of the daemon, never authorized (D10). The watch lives in
//! memory: after a restart, the liveness sweep watches again the nodes that run
//! ([`DialogWatch::watch_running`]) and adopts those waiting on a dialog
//! ([`DialogWatch::adopt`]), so their wait still lifts.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use pdo_harness::probes::{DialogMoment, HarnessDialog};
use pdo_runner::AttemptKey;
use tracing::{info, warn};

use crate::application::append_event::Appended;
use crate::application::events::{append_event_after, load_events};
use crate::domain::declared_wait::wait_under_dialog;
use crate::domain::event::{Event, EventKind};
use crate::domain::harness_dialog::{
    awaiting_payload, dialog_facts, next_step, DialogFacts, DialogStep, Sight,
    SOURCE_DIALOG_ANSWERED,
};
use crate::domain::projection;
use crate::domain::state::{NodeStatus, RunState, AWAITING_CAUSE_HARNESS_DIALOG};
use crate::Runs;

/// How often the watched terminals are read: the wait shows within seconds.
pub const DIALOG_TICK: Duration = Duration::from_secs(2);

/// How long after its start a Tentative is watched for a dialog of its start: a
/// harness shows those before it takes its prompt.
pub const STARTING_WINDOW: Duration = Duration::from_secs(180);

/// How often the terminal of a node at work, no dialog on it, is read: not
/// every terminal of the instance, some on another machine, every two seconds.
pub const QUIET_PERIOD: Duration = Duration::from_secs(10);

/// How often the log of a node is read while a dialog stays on its screen and
/// nothing changes: only an answer typed in the terminal (or a node that moved
/// on) can change anything then, and the dialog leaving the screen is seen
/// without it.
const LOG_PERIOD: Duration = Duration::from_secs(10);

/// One watched Tentative.
#[derive(Debug, Clone)]
struct Watched {
    key: AttemptKey,
    harness: String,
    /// Until when its harness may show a dialog of its start.
    starting_until: Instant,
    /// This watch declared (or adopted) a wait: its lift is to be seen.
    declared: bool,
    /// The last reading showed a question asked at work: the next one tells
    /// whether it stays.
    seen: bool,
    /// When the terminal was last read.
    looked_at: Option<Instant>,
    /// When the Run's log was last read for the dialog on the screen.
    read_at: Option<Instant>,
}

impl Watched {
    /// A Tentative started `age` ago.
    fn new(key: AttemptKey, harness: &str, age: Duration, declared: bool) -> Self {
        Self {
            key,
            harness: harness.to_string(),
            starting_until: Instant::now() + STARTING_WINDOW.saturating_sub(age),
            declared,
            seen: false,
            looked_at: None,
            read_at: None,
        }
    }

    /// Whether its terminal is to be read at `now`, a tick of the watch.
    fn due(&self, now: Instant) -> bool {
        now < self.starting_until
            || self.seen
            || self.declared
            // Half a tick early rather than a whole one late.
            || lapsed(self.looked_at, QUIET_PERIOD - DIALOG_TICK / 2, now)
    }

    /// What it shows at `now`, `shown` read on its terminal. A wait lifted
    /// without the dialog leaving the screen (an answer typed, the screen not
    /// drawn yet) counts the readings again.
    fn sight(&self, shown: Option<&'static HarnessDialog>, now: Instant) -> Sight {
        Sight {
            shown,
            twice: self.seen && !self.declared,
            starting: now < self.starting_until,
        }
    }

    /// Whether the Run's log is to be read for `sight`: never while nothing is
    /// on the screen and nothing declared.
    fn reads_the_log(&self, sight: &Sight, now: Instant) -> bool {
        if self.declared && sight.shown.is_none() {
            return true;
        }
        (self.declared || sight.worth_the_log()) && lapsed(self.read_at, LOG_PERIOD, now)
    }
}

/// Whether `period` went by since `at`, or nothing happened yet.
fn lapsed(at: Option<Instant>, period: Duration, now: Instant) -> bool {
    at.is_none_or(|at| now.saturating_duration_since(at) >= period)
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
            Watched::new(key, harness, Duration::ZERO, false),
        );
    }

    /// Watch a Tentative started `age` ago that the watch does not know (a
    /// restart of the daemon), whatever its age: its harness may ask at any time.
    pub fn watch_running(&self, key: AttemptKey, session: &str, harness: &str, age: Duration) {
        if pdo_harness::probes::has_blocking_dialogs(harness) {
            self.watch_unknown(session, Watched::new(key, harness, age, false));
        }
    }

    /// Watch again a Tentative found waiting on a dialog its watch forgot (a
    /// restart of the daemon): its lift is to be seen.
    pub fn adopt(&self, key: AttemptKey, session: &str, harness: &str) {
        self.watch_unknown(session, Watched::new(key, harness, STARTING_WINDOW, true));
    }

    /// Watch `tentative` in `session`, unless it is the one already watched there.
    fn watch_unknown(&self, session: &str, tentative: Watched) {
        let mut watched = self.lock();
        if watched.get(session).is_none_or(|w| w.key != tentative.key) {
            watched.insert(session.to_string(), tentative);
        }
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

    /// Change what is known of `key`, watched in `session`; nothing when
    /// another Tentative took its place meanwhile.
    fn update(&self, session: &str, key: &AttemptKey, change: impl FnOnce(&mut Watched)) {
        if let Some(watched) = self.lock().get_mut(session).filter(|w| w.key == *key) {
            change(watched);
        }
    }

    fn forget(&self, session: &str, key: &AttemptKey) {
        let mut watched = self.lock();
        if watched.get(session).is_some_and(|w| w.key == *key) {
            watched.remove(session);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Watched>> {
        self.watched.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What the watch forgot in a restart of the daemon, seen by the liveness
/// sweep on the Tentative `key` of `run`: a node that runs, or waits on
/// something else, is watched again; one waiting on its harness's dialog is
/// adopted, its lift is seen.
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
    let on_a_dialog = node
        .awaiting
        .as_ref()
        .is_some_and(|a| a.cause == AWAITING_CAUSE_HARNESS_DIALOG);
    match node.lap_status(key.iter) {
        Some(NodeStatus::AwaitingUser) if on_a_dialog => watch.adopt(key, session, harness),
        Some(NodeStatus::Running | NodeStatus::AwaitingUser) => {
            // A start its log does not date is an old one.
            let age = started_ago(events, &key.node_id, key.iter, now).unwrap_or(STARTING_WINDOW);
            watch.watch_running(key, session, harness, age);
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
    let now = Instant::now();
    if !watched.due(now) {
        return;
    }
    let watch = runs.dialog_watch();
    let key = &watched.key;
    let sessions = runs.runner();
    // A dead session is the liveness sweep's (CORE-399): « 2 » exits the harness.
    if !sessions.session_alive(session) {
        watch.forget(session, key);
        return;
    }
    watch.update(session, key, |w| w.looked_at = Some(now));
    // A capture that failed (a relay hiccup) says nothing: never a lift.
    let Some(pane) = sessions.capture(session) else {
        return;
    };
    let shown = pdo_harness::probes::blocking_dialog(&watched.harness, &pane);
    let sight = watched.sight(shown, now);
    let reads_the_log = watched.reads_the_log(&sight, now);
    watch.update(session, key, |w| {
        w.seen = shown.is_some_and(|dialog| dialog.moment == DialogMoment::AnyTime);
        w.read_at = match shown {
            None => None,
            Some(_) if reads_the_log => Some(now),
            Some(_) => w.read_at,
        };
    });
    if !reads_the_log {
        return;
    }
    let events = match load_events(runs, &key.run_id).await {
        Ok(events) => events,
        Err(e) => {
            warn!("{key}: the dialog watch could not read its Run's log: {e}");
            return;
        }
    };
    let Some(run) = projection::project(&events) else {
        watch.forget(session, key);
        return;
    };
    let facts = dialog_facts(&events, &run, key, &watched.harness);
    if watched.declared && !matches!(facts, DialogFacts::AwaitingDialog(_)) {
        // Lifted by an answer typed in the terminal, or replaced: a dialog still
        // there is another question, to be seen twice again.
        watch.update(session, key, |w| {
            w.declared = false;
            w.read_at = None;
        });
        // Typed in the terminal: what the dialog covered is waited for again.
        let lap = run.nodes.get(&key.node_id);
        let lap = lap.and_then(|node| node.lap_status(key.iter));
        if lap == Some(&NodeStatus::Running) {
            covered_wait_is_back(runs, &events, key).await;
        }
    }
    // Written on this reading only: a turn end written since says the dialog is
    // answered, and a lift after it would lose it. Read again at the next tick.
    let (event, declared) = match next_step(&facts, sight) {
        DialogStep::Keep => return,
        DialogStep::Done => return watch.forget(session, key),
        DialogStep::Declare(dialog) => (
            node_event(key, EventKind::NodeAwaitingUser, awaiting_payload(dialog)),
            Some(dialog),
        ),
        DialogStep::Lift => {
            let payload = serde_json::json!({ "source": SOURCE_DIALOG_ANSWERED });
            (node_event(key, EventKind::NodeResumed, payload), None)
        }
    };
    match append_event_after(runs, &event, &events).await {
        Ok(Appended::Written) => {
            watch.update(session, key, |w| w.declared = declared.is_some());
            match declared {
                Some(dialog) => info!(
                    "{key}: its harness asks « {} »: awaiting the user",
                    dialog.id
                ),
                None => {
                    info!("{key}: its harness's dialog is answered: resumed");
                    covered_wait_is_back(runs, &events, key).await;
                }
            }
        }
        Ok(Appended::NoOp { .. }) => watch.update(session, key, |w| w.read_at = None),
        Err(e) => match declared {
            Some(_) => warn!("{key}: the wait on its harness's dialog was not declared: {e}"),
            None => warn!("{key}: the answered dialog did not lift the wait: {e}"),
        },
    }
}

/// The dialog of `key` is answered (`events`, up to it): the wait a resume had
/// declared again, which that dialog covered, is declared again (CORE-563).
async fn covered_wait_is_back(runs: &Runs, events: &[Event], key: &AttemptKey) {
    if let Some(wait) = wait_under_dialog(events, &key.node_id, key.iter) {
        runs.waits_again(key, Some(&wait)).await;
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
    use pdo_harness::probes::CLAUDE_DIALOGS;

    fn key(node: &str, attempt: u32) -> AttemptKey {
        AttemptKey::new("r", node, 1, attempt)
    }

    /// The one Tentative `watch` knows.
    fn only(watch: &DialogWatch) -> Watched {
        let mut all = watch.snapshot();
        assert_eq!(all.len(), 1);
        all.remove(0).1
    }

    fn starting(watched: &Watched) -> bool {
        Instant::now() < watched.starting_until
    }

    #[test]
    fn only_a_harness_with_dialogs_is_watched_and_an_adoption_keeps_a_watch() {
        let watch = DialogWatch::default();
        watch.watch(key("n", 1), "s-pi", "pi");
        watch.watch_running(key("n", 1), "s-pi", "pi", Duration::ZERO);
        assert!(!watch.watches("s-pi"));
        watch.watch(key("n", 1), "s", "claude");
        assert!(watch.watches("s"));
        watch.adopt(key("n", 1), "s", "claude");
        assert!(starting(&only(&watch)));
        assert!(!only(&watch).declared);
        watch.forget("s", &key("n", 1));
        watch.adopt(key("n", 1), "s", "claude");
        assert!(!starting(&only(&watch)));
        assert!(only(&watch).declared);
    }

    #[test]
    fn a_node_running_at_a_restart_is_watched_whatever_its_age() {
        for (age, young) in [
            (Duration::from_secs(5), true),
            (STARTING_WINDOW, false),
            (Duration::from_secs(400 * 24 * 3600), false),
        ] {
            let watch = DialogWatch::default();
            watch.watch_running(key("n", 1), "s", "claude", age);
            assert_eq!(starting(&only(&watch)), young, "{age:?}");
        }
    }

    #[test]
    fn a_new_tentative_takes_the_place_of_the_one_watched_in_its_session() {
        let watch = DialogWatch::default();
        watch.watch(key("n", 1), "s", "claude");
        watch.watch_running(key("n", 2), "s", "claude", STARTING_WINDOW);
        assert_eq!(only(&watch).key, key("n", 2));
        // What a pass still knows of the old one changes nothing of it.
        watch.update("s", &key("n", 1), |w| w.declared = true);
        assert!(!only(&watch).declared);
        watch.forget("s", &key("n", 1));
        assert!(watch.watches("s"));
    }

    #[test]
    fn a_node_at_work_is_read_every_ten_seconds_and_at_each_tick_when_it_matters() {
        let now = Instant::now() + STARTING_WINDOW;
        let mut working = Watched::new(key("n", 1), "claude", STARTING_WINDOW, false);
        assert!(working.due(now), "never read yet");
        working.looked_at = Some(now);
        assert!(!working.due(now + DIALOG_TICK));
        assert!(!working.due(now + DIALOG_TICK * 4));
        assert!(working.due(now + QUIET_PERIOD - Duration::from_millis(100)));

        let tick = now + DIALOG_TICK;
        let seen = Watched {
            seen: true,
            ..working.clone()
        };
        let declared = Watched {
            declared: true,
            ..working.clone()
        };
        let starting = Watched {
            starting_until: tick + DIALOG_TICK,
            ..working
        };
        for watched in [seen, declared, starting] {
            assert!(watched.due(tick), "{watched:?}");
        }
    }

    #[test]
    fn the_log_is_read_only_for_a_dialog_to_declare_or_a_wait_to_lift() {
        let now = Instant::now() + STARTING_WINDOW;
        let question = CLAUDE_DIALOGS
            .iter()
            .find(|d| d.moment == DialogMoment::AnyTime);
        let reads = |w: &Watched, shown, now| w.reads_the_log(&w.sight(shown, now), now);
        let mut watched = Watched::new(key("n", 1), "claude", STARTING_WINDOW, false);
        assert!(!reads(&watched, None, now));
        assert!(!reads(&watched, question, now), "seen once");
        watched.seen = true;
        assert!(reads(&watched, question, now), "seen twice");
        watched.read_at = Some(now);
        assert!(!reads(&watched, question, now + DIALOG_TICK));
        watched.declared = true;
        assert!(!reads(&watched, question, now + DIALOG_TICK));
        assert!(reads(&watched, question, now + LOG_PERIOD));
        assert!(reads(&watched, None, now + DIALOG_TICK), "answered");
        // A wait lifted elsewhere: the dialog still there is seen anew.
        assert!(!watched.sight(question, now).twice);
    }
}
