//! What the daemon knows of a Runner's sessions between two heartbeats: the
//! probes the Runner sends, and how old they are. A death the Runner reports
//! after a session's launch is kept, however soon it came. A Runner whose heartbeat is
//! late is never read as one whose sessions died: its probes answer
//! « unknown », and the liveness sweep finds no death there.

use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::domain::contract::SessionProbe;

/// The probes of one Runner's sessions.
#[derive(Debug)]
pub struct ProbeCache {
    /// Past it without a heartbeat, the Runner's state is unknown.
    timeout: Duration,
    last_beat: Option<Instant>,
    sessions: HashMap<String, SessionProbe>,
    /// When the daemon launched each session (and the wall clock then): a
    /// report the Runner built before that launch says nothing of it.
    launched_at: HashMap<String, (Instant, u64)>,
}

impl ProbeCache {
    pub fn new(timeout: Duration) -> Self {
        Self {
            timeout,
            last_beat: None,
            sessions: HashMap::new(),
            launched_at: HashMap::new(),
        }
    }

    /// The Runner is alive at `now`.
    pub fn beat(&mut self, now: Instant) {
        self.last_beat = Some(now);
    }

    /// The Runner reported its sessions at `now`: the report replaces what
    /// was known; a session it no longer lists is gone.
    pub fn report(&mut self, probes: Vec<SessionProbe>, now: Instant) {
        self.beat(now);
        // A session launched within the last timeout may postdate the report.
        let timeout = self.timeout;
        let recent: HashMap<String, u64> = self
            .launched_at
            .iter()
            .filter(|(_, (at, _))| now.saturating_duration_since(*at) <= timeout)
            .map(|(name, (_, wall))| (name.clone(), *wall))
            .collect();
        // Its death counts when it closed after the launch: the Runner
        // reports a dead session once, so a death dropped here is lost. A
        // death without its closing time is taken as is. tmux writes that
        // time in whole seconds: a death within the second of the launch is
        // dropped, as the kill of a restart that relaunched within it (the
        // Runner tells such a death itself, `SessionEnded`).
        let reported: HashMap<String, SessionProbe> = probes
            .into_iter()
            .filter(|p| match recent.get(&p.session) {
                Some(launched_ms) if !p.alive => {
                    p.closed_ms.is_none_or(|closed| closed >= *launched_ms)
                }
                _ => true,
            })
            .map(|p| (p.session.clone(), p))
            .collect();
        for (name, probe) in self.sessions.iter_mut() {
            if !reported.contains_key(name) && probe.alive && !recent.contains_key(name) {
                probe.alive = false;
                probe.closed_ms.get_or_insert_with(epoch_ms_now);
            }
        }
        self.sessions.extend(reported);
        self.launched_at
            .retain(|_, (at, _)| now.saturating_duration_since(*at) <= timeout);
    }

    /// The daemon launched `session` on the Runner: alive until a report says
    /// otherwise.
    pub fn launched(&mut self, session: &str) {
        self.launched_at
            .insert(session.to_string(), (Instant::now(), epoch_ms_now()));
        self.sessions.insert(
            session.to_string(),
            SessionProbe {
                session: session.to_string(),
                alive: true,
                last_output_ms: Some(epoch_ms_now()),
                closed_ms: None,
            },
        );
    }

    /// The daemon killed `session`.
    pub fn killed(&mut self, session: &str) {
        self.launched_at.remove(session);
        if let Some(probe) = self.sessions.get_mut(session) {
            probe.alive = false;
            probe.closed_ms.get_or_insert_with(epoch_ms_now);
        }
    }

    /// Whether the Runner's heartbeat is recent at `now`.
    pub fn fresh(&self, now: Instant) -> bool {
        self.last_beat
            .is_some_and(|beat| now.saturating_duration_since(beat) <= self.timeout)
    }

    /// Whether `session` is alive: `None` when the Runner's state is unknown
    /// (no heartbeat within the timeout), never a death.
    pub fn alive(&self, session: &str, now: Instant) -> Option<bool> {
        if !self.fresh(now) {
            return None;
        }
        Some(self.sessions.get(session).is_some_and(|p| p.alive))
    }

    /// When `session` last wrote to its terminal.
    pub fn last_output_at(&self, session: &str) -> Option<SystemTime> {
        self.sessions
            .get(session)
            .and_then(|p| p.last_output_ms)
            .map(from_epoch_ms)
    }

    /// When `session` died, if the Runner saw it die.
    pub fn closed_at(&self, session: &str) -> Option<SystemTime> {
        self.sessions
            .get(session)
            .filter(|p| !p.alive)
            .and_then(|p| p.closed_ms)
            .map(from_epoch_ms)
    }
}

fn epoch_ms_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

/// Epoch milliseconds as a time.
pub fn from_epoch_ms(ms: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(ms)
}

/// A time as epoch milliseconds.
pub fn to_epoch_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(session: &str, alive: bool) -> SessionProbe {
        SessionProbe {
            session: session.into(),
            alive,
            last_output_ms: Some(1_000),
            closed_ms: None,
        }
    }

    #[test]
    fn without_a_heartbeat_past_the_timeout_a_session_is_unknown_never_dead() {
        let mut cache = ProbeCache::new(Duration::from_secs(10));
        let t0 = Instant::now();
        cache.report(vec![probe("s", true)], t0);
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(5)), Some(true));
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(11)), None);
        assert_eq!(cache.alive("gone", t0 + Duration::from_secs(11)), None);
    }

    #[test]
    fn a_session_missing_from_a_report_is_dead_with_its_closing_time() {
        let mut cache = ProbeCache::new(Duration::from_secs(10));
        let t0 = Instant::now();
        cache.report(vec![probe("a", true), probe("b", true)], t0);
        cache.report(vec![probe("a", true)], t0);
        assert_eq!(cache.alive("b", t0), Some(false));
        assert!(cache.closed_at("b").is_some());
        assert!(cache.closed_at("a").is_none());
        assert_eq!(cache.last_output_at("a"), Some(from_epoch_ms(1_000)));
    }

    #[test]
    fn a_report_older_than_a_launch_does_not_kill_the_session() {
        let mut cache = ProbeCache::new(Duration::from_secs(10));
        let now = Instant::now();
        cache.launched("s");
        // The death of the session of the same name before this launch.
        let mut before = probe("s", false);
        before.closed_ms = Some(epoch_ms_now() - 60_000);
        cache.report(vec![before], now);
        assert_eq!(cache.alive("s", now), Some(true));
        cache.report(vec![], now);
        assert_eq!(cache.alive("s", now), Some(true));
    }

    #[test]
    fn a_death_after_the_launch_counts_even_within_the_timeout_and_stays() {
        let mut cache = ProbeCache::new(Duration::from_secs(30));
        let t0 = Instant::now();
        cache.beat(t0);
        cache.launched("s");
        // It died a second after its launch: the Runner reports it once.
        let mut dead = probe("s", false);
        dead.closed_ms = Some(epoch_ms_now() + 1_000);
        cache.report(vec![dead], t0 + Duration::from_secs(5));
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(5)), Some(false));
        // Then it no longer lists it: still dead.
        cache.report(vec![], t0 + Duration::from_secs(10));
        cache.report(vec![], t0 + Duration::from_secs(40));
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(40)), Some(false));
        assert!(cache.closed_at("s").is_some());
    }

    #[test]
    fn a_death_without_its_closing_time_counts_within_the_timeout() {
        let mut cache = ProbeCache::new(Duration::from_secs(30));
        let t0 = Instant::now();
        cache.launched("s");
        cache.report(vec![probe("s", false)], t0);
        assert_eq!(cache.alive("s", t0), Some(false));
    }

    #[test]
    fn a_launched_session_is_alive_until_reported_otherwise() {
        let mut cache = ProbeCache::new(Duration::from_secs(10));
        let t0 = Instant::now();
        cache.beat(t0);
        cache.launched("s");
        assert_eq!(cache.alive("s", t0), Some(true));
        cache.killed("s");
        assert_eq!(cache.alive("s", t0), Some(false));
    }

    #[test]
    fn a_runner_never_heard_from_is_unknown() {
        let cache = ProbeCache::new(Duration::from_secs(10));
        assert_eq!(cache.alive("s", Instant::now()), None);
    }
}
