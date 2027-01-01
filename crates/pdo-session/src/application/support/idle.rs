//! The idle watch of the Agents de support: each live agent's clock, started
//! over by its person's input; once the instance's idle timeout runs out, on
//! the daemon's machine « Still there? », then the agent closed when nobody
//! answers, and on a provided Runner the agent set aside. And what changed of
//! an agent, told on the bus for every tab of its Actor.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};
use pdo_kernel::event_bus::guarded;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::{debug, info, warn};

use super::ports::SupportPlace;
use super::{Support, SupportError};
use crate::domain::names::SUPPORT_SESSION_PREFIX;
use crate::domain::support_idle::{
    is_terminal_reply, rfc3339, IdleStep, Idleness, SupportChange, SUPPORT_AGENT_CHANGED,
};

/// How often the watch looks at the agents.
pub const IDLE_WATCH_INTERVAL: Duration = Duration::from_secs(5);

/// What the watch knows of one live agent.
pub(super) struct Watched {
    pub(super) idleness: Idleness,
    /// The last output seen: a later one is a new answer.
    pub(super) last_output: Option<SystemTime>,
    /// The timeout « Still there? » was asked after, in seconds.
    pub(super) asked_after_secs: Option<u32>,
    /// Which start of a clock this is: a pass of the watch that listed the
    /// sessions before it started does not take it for gone.
    started: u64,
}

impl Watched {
    fn new(at: DateTime<Utc>, last_output: Option<SystemTime>, started: u64) -> Self {
        Self {
            idleness: Idleness::new(at),
            last_output,
            asked_after_secs: None,
            started,
        }
    }
}

impl Support {
    pub(super) fn watched(&self) -> std::sync::MutexGuard<'_, HashMap<String, Watched>> {
        match self.idle.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// The agent `session` opened now: its clock starts, and what it wrote so
    /// far is no new answer.
    pub(super) fn start_clock(&self, session: &str) {
        let started = self.starts.fetch_add(1, Ordering::SeqCst) + 1;
        let terminal = self.live(session).map(|live| live.terminal);
        let output = terminal.and_then(|name| self.sessions.tmux.last_output_at(&name));
        let watched = Watched::new(self.clock.now(), output, started);
        self.watched().insert(session.to_string(), watched);
        self.tell(session, SupportChange::Opened);
    }

    /// Its person typed into the terminal `terminal`: when that is an Agent
    /// de support's, its clock starts over. Any other session's, nothing.
    /// `bytes` the terminal sends on its own (focus reports, answers to the
    /// harness's queries) are nobody's input.
    pub fn note_input(&self, terminal: &str, bytes: &[u8]) {
        if is_terminal_reply(bytes) {
            return;
        }
        if let Some(session) = self.session_of_terminal(terminal) {
            self.input(&session);
        }
    }

    /// Input reached `session` now. When it answered « Still there? », every
    /// tab hears it.
    pub(super) fn input(&self, session: &str) {
        let now = self.clock.now();
        // Told under the lock: a pass of the watch asking at the same moment
        // tells its question before this answer, never after.
        let mut watched = self.watched();
        let entry = watched
            .entry(session.to_string())
            .or_insert_with(|| Watched::new(now, None, 0));
        entry.asked_after_secs = None;
        if entry.idleness.input(now) {
            self.tell(session, SupportChange::Active);
        }
    }

    /// « Keep »: the agent of `actor` stays, its clock starts over. An input
    /// from its person, so the Operation of a question: `session` × `ask` on
    /// its session.
    pub fn keep(&self, actor: &Actor) -> Result<String, SupportError> {
        let session = self.may_ask(actor)?;
        if self.live(&session).is_none() {
            return Err(SupportError::NotOpen);
        }
        self.input(&session);
        Ok(session)
    }

    /// One pass of the watch: the live agents' clocks at the instance's idle
    /// timeout. An agent that outlived a daemon restart starts its clock now;
    /// one gone on its own is told closed; one idle on the daemon's machine
    /// asks « Still there? », and closes once it went unanswered; one idle on
    /// a provided Runner is set aside; one that wrote since the last pass is
    /// told answered. One its Runner prepares, or set aside, is left alone.
    pub async fn watch_idle_once(&self) {
        let timeout = self.agents.idle_timeout().await;
        let timeout_secs = u32::try_from(timeout.as_secs()).unwrap_or(u32::MAX);
        // The clocks started from here on belong to sessions the list below
        // may not hold yet.
        let listed_after = self.starts.load(Ordering::SeqCst);
        let mut live = HashMap::new();
        for (name, agent) in self.all_live() {
            let provided = match self.sessions.runs.place(&agent.run_id).await {
                SupportPlace::On(_) => true,
                SupportPlace::Here => false,
            };
            let output = self.sessions.tmux.last_output_at(&agent.terminal);
            live.insert(name, (agent, provided, output));
        }
        let now = self.clock.now();
        let mut changes = Vec::new();
        let (mut to_close, mut to_set_aside) = (Vec::new(), Vec::new());
        {
            let mut watched = self.watched();
            let gone: Vec<String> = watched
                .iter()
                .filter(|(name, w)| !live.contains_key(*name) && w.started <= listed_after)
                .map(|(name, _)| name.clone())
                .collect();
            for name in gone {
                watched.remove(&name);
                changes.push((name, SupportChange::Closed { idle: false }));
            }
            for (name, (agent, provided, output)) in live {
                let entry = watched
                    .entry(name.clone())
                    .or_insert_with(|| Watched::new(now, output, 0));
                if agent.is_preparing() {
                    entry.idleness.input(now);
                    continue;
                }
                if let Some(output) = output {
                    if entry.last_output.is_some_and(|seen| output > seen) {
                        changes.push((
                            name.clone(),
                            SupportChange::Answered {
                                last_output_at: rfc3339(output.into()),
                            },
                        ));
                    }
                    if entry.last_output.is_none_or(|seen| output > seen) {
                        entry.last_output = Some(output);
                    }
                }
                if agent.is_set_aside() {
                    continue;
                }
                if provided {
                    if entry.idleness.ran_out(now, timeout) {
                        to_set_aside.push((name, agent.run_id));
                    }
                    continue;
                }
                match entry.idleness.step(now, timeout) {
                    IdleStep::Ask { closes_at } => {
                        entry.asked_after_secs = Some(timeout_secs);
                        changes.push((
                            name,
                            SupportChange::Idle {
                                closes_at: rfc3339(closes_at),
                                closes_in_secs: entry.idleness.closes_in_secs(now).unwrap_or(0),
                                idle_timeout_secs: timeout_secs,
                            },
                        ));
                    }
                    IdleStep::Close => to_close.push(name),
                    IdleStep::Wait => {}
                }
            }
            // Told under the lock: an input that answers the question at the
            // same moment tells its answer after it.
            for (name, change) in changes {
                self.tell(&name, change);
            }
        }
        for name in to_close {
            // A Keep or a keystroke may have answered since: then it stays.
            if !self.still_unanswered(&name) {
                continue;
            }
            match self.end(&name, None).await {
                Ok(true) => {
                    info!("Closed support agent {name}: nobody answered « Still there? »");
                }
                Ok(false) => {}
                Err(e) => {
                    warn!("Support agent {name}, idle, was not closed: {e:?}");
                    continue;
                }
            }
            self.tell(&name, SupportChange::Closed { idle: true });
        }
        for (name, run_id) in to_set_aside {
            self.set_idle_aside(&name, &run_id, timeout_secs).await;
        }
    }

    /// Set the agent `session`, without a question for `idle_secs`, aside:
    /// one at work, or that cannot be, is asked again at the next pass.
    async fn set_idle_aside(&self, session: &str, run_id: &str, idle_secs: u32) {
        // Written first: a tab told of it by its Run reads for how long.
        self.remember(session, |record| record.aside_after_secs = Some(idle_secs));
        match self.sessions.runs.set_aside(run_id).await {
            Ok(()) => {
                info!("Set support agent {session} aside: no question for {idle_secs}s");
                self.tell(session, SupportChange::SetAside { idle_secs });
            }
            Err(why) => {
                debug!("Support agent {session} is idle and not set aside yet: {why}");
                self.remember(session, |record| record.aside_after_secs = None);
            }
        }
    }

    /// Close what an earlier version left: agents outside any Run, which
    /// nothing drives any more. Blocking: it asks tmux.
    pub fn close_former(&self) {
        for name in self.sessions.tmux.list_pdo_sessions() {
            if name.starts_with(SUPPORT_SESSION_PREFIX) {
                info!("Closed support agent {name}, opened by an earlier version");
                self.sessions.tmux.kill(&name);
            }
        }
    }

    /// Whether « Still there? » is still asked of `session` and its time ran
    /// out; then its clock is dropped, so no input can answer it any more.
    fn still_unanswered(&self, session: &str) -> bool {
        let now = self.clock.now();
        let mut watched = self.watched();
        let due = watched
            .get(session)
            .and_then(|w| w.idleness.closes_at())
            .is_some_and(|at| now >= at);
        if due {
            watched.remove(session);
        }
        due
    }

    /// Run the watch every `every`, for as long as the daemon serves.
    pub async fn watch_idle(&self, every: Duration) {
        let mut tick = tokio::time::interval(every);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            self.watch_idle_once().await;
        }
    }

    /// Tell what changed of the agent `session`, on the bus: `/ws` relays it
    /// to the connections that may read its session.
    pub(super) fn tell(&self, session: &str, change: SupportChange) {
        let read = Operation::new(ResourceKind::Session, Verb::Read).on(session);
        let message = serde_json::json!({
            "type": SUPPORT_AGENT_CHANGED,
            "support_session": session,
            "support": change,
        });
        self.events.publish(guarded(message, &read));
    }
}
