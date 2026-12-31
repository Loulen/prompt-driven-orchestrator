//! What the daemon knows of a Runner's sessions between two heartbeats: the
//! probes the Runner sends, and how old they are. A death the Runner reports
//! after a session's launch is kept, however soon it came. A Runner whose heartbeat is
//! late is never read as one whose sessions died: its probes answer
//! « unknown », and the liveness sweep finds no death there. A session whose
//! launch the Runner has not answered yet is *en lancement*: alive for the
//! sweep until the answer, its failure or its timeout (CORE-506). A session
//! the daemon stopped is not brought back by a report the Runner wrote before
//! that stop (CORE-727). Until the first report on a link, a session nothing
//! was told of is « unknown » too: not alive, and not dead either (CORE-737).

use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::in_launch::SessionsInLaunch;
use crate::domain::contract::{HostDiagnostics, SessionProbe};

/// A stop the daemon sent for a session.
#[derive(Debug, Clone, Copy)]
struct Stop {
    /// When it was sent, then when the Runner confirmed it.
    at: Instant,
    /// The Runner answered that it stopped the session.
    confirmed: bool,
}

impl Stop {
    /// Whether it still says more than a report at `now`: until its answer,
    /// however long the Runner takes (a stop waits behind a launch), then for
    /// `timeout`, past which no report written before it is still on its way.
    fn stands(&self, now: Instant, timeout: Duration) -> bool {
        !self.confirmed || now.saturating_duration_since(self.at) <= timeout
    }
}

/// The probes of one Runner's sessions.
#[derive(Debug)]
pub struct ProbeCache {
    /// Past it without a heartbeat, the Runner's state is unknown.
    timeout: Duration,
    last_beat: Option<Instant>,
    sessions: HashMap<String, SessionProbe>,
    /// The Runner reported its sessions on the current link: one it does not
    /// list is dead, not unknown.
    reported: bool,
    /// When the daemon launched each session (and the wall clock then): a
    /// report the Runner built before that launch says nothing of it.
    launched_at: HashMap<String, (Instant, u64)>,
    /// The Tentatives whose launch is reserved or sent and not answered yet.
    launching: SessionsInLaunch,
    /// The sessions the daemon stopped, until their next launch.
    stops: HashMap<String, Stop>,
    /// The diagnostics of the Runner's machine its last report carried.
    host: Option<HostDiagnostics>,
}

impl ProbeCache {
    pub fn new(timeout: Duration) -> Self {
        Self {
            timeout,
            last_beat: None,
            sessions: HashMap::new(),
            reported: false,
            launched_at: HashMap::new(),
            launching: SessionsInLaunch::default(),
            stops: HashMap::new(),
            host: None,
        }
    }

    /// The Runner is alive at `now`. It says nothing of its sessions.
    pub fn beat(&mut self, now: Instant) {
        self.last_beat = Some(now);
    }

    /// A link to the Runner starts to open: no report came on it yet.
    pub fn opening(&mut self) {
        self.reported = false;
    }

    /// The link opened at `now`, the Runner declaring the sessions `declared`
    /// live: alive until its first report. Not when that report was already
    /// read, newer than the declaration, nor one the daemon stopped
    /// ([`Self::stopping`]).
    pub fn opened<'a>(&mut self, now: Instant, declared: impl IntoIterator<Item = &'a str>) {
        self.beat(now);
        if self.reported {
            return;
        }
        for session in declared {
            let stop = self.stops.get(session);
            if stop.is_some_and(|stop| stop.stands(now, self.timeout)) {
                continue;
            }
            let last_output_ms = self.sessions.get(session).and_then(|p| p.last_output_ms);
            self.sessions.insert(
                session.to_string(),
                SessionProbe {
                    session: session.to_string(),
                    alive: true,
                    last_output_ms,
                    closed_ms: None,
                },
            );
        }
    }

    /// The Runner reported its sessions at `now`: the report replaces what
    /// was known; a session it no longer lists is gone, and one the daemon
    /// stopped is not alive again ([`Self::stopping`]). `host`, the
    /// diagnostics of its machine, replaces the last ones: a Runner that
    /// sends none has none.
    pub fn report(
        &mut self,
        probes: Vec<SessionProbe>,
        host: Option<HostDiagnostics>,
        now: Instant,
    ) {
        self.beat(now);
        self.reported = true;
        self.host = host;
        // A session launched within the last timeout may postdate the report.
        let timeout = self.timeout;
        let recent: HashMap<String, u64> = self
            .launched_at
            .iter()
            .filter(|(_, (at, _))| now.saturating_duration_since(*at) <= timeout)
            .map(|(name, (_, wall))| (name.clone(), *wall))
            .collect();
        let stops = &self.stops;
        let stopped = |session: &str| stops.get(session).is_some_and(|s| s.stands(now, timeout));
        // Its death counts when it closed after the launch: the Runner
        // reports a dead session once, so a death dropped here is lost. A
        // death without its closing time is taken as is. tmux writes that
        // time in whole seconds: a death within the second of the launch is
        // dropped, as the kill of a restart that relaunched within it (the
        // Runner tells such a death itself, `SessionEnded`).
        let reported: HashMap<String, SessionProbe> = probes
            .into_iter()
            .filter(|p| !(p.alive && stopped(&p.session)))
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
        self.stops.retain(|_, stop| stop.stands(now, timeout));
        self.launching.expire(now);
    }

    /// The daemon launched `session` on the Runner: alive until a report says
    /// otherwise.
    pub fn launched(&mut self, session: &str) {
        self.stops.remove(session);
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

    /// The launch of Tentative `attempt` of `session` is reserved or sent:
    /// alive for the sweep until the Runner answers
    /// ([`Self::launch_answered`]) or `until` passes, whatever a report says
    /// meanwhile. Marked again, it keeps whether it was stopped.
    pub fn launching(&mut self, session: &str, attempt: u32, until: Instant) {
        self.launching.mark(session, attempt, until);
    }

    /// The Runner answered the launch of Tentative `attempt` of `session`:
    /// `created` when it created the session. Whether the session lives on:
    /// not when the launch failed, nor when the daemon stopped it while it
    /// launched. Another Tentative still in launch stays so.
    pub fn launch_answered(&mut self, session: &str, attempt: u32, created: bool) -> bool {
        let stopped = self.launching.answered(session, attempt);
        if created && !stopped {
            self.launched(session);
            return true;
        }
        if created {
            self.dead(session);
        }
        false
    }

    /// The daemon killed `session`, whatever Tentative it runs: one in
    /// launch is stopped too.
    pub fn killed(&mut self, session: &str) {
        self.launching.stop_session(session);
        self.dead(session);
    }

    /// The daemon is about to send the stop of `session`: killed, and no
    /// report brings it back until the Runner answers
    /// ([`Self::stop_answered`]) or the session is launched again. For a stop
    /// the daemon sends, not for a death it learns of ([`Self::killed`]): a
    /// newer Tentative may already run under the same name.
    pub fn stopping(&mut self, session: &str, now: Instant) {
        self.killed(session);
        self.stops.insert(
            session.to_string(),
            Stop {
                at: now,
                confirmed: false,
            },
        );
    }

    /// The Runner answered the stop of `session` (`confirmed`), or gave no
    /// answer: that one proves nothing, the next report is believed. A
    /// session launched since is left alone.
    pub fn stop_answered(&mut self, session: &str, confirmed: bool, now: Instant) {
        if !confirmed {
            self.stops.remove(session);
        } else if let Some(stop) = self.stops.get_mut(session) {
            *stop = Stop { at: now, confirmed };
        }
    }

    /// The daemon stopped `session` because it ran Tentative `attempt`: a
    /// later Tentative in launch is not.
    pub fn stopped_tentative(&mut self, session: &str, attempt: u32) {
        self.launching.stop_tentative(session, attempt);
        self.dead(session);
    }

    /// `session` is dead, one never heard of included: that death is known
    /// before the first report too.
    fn dead(&mut self, session: &str) {
        self.launched_at.remove(session);
        let probe = self
            .sessions
            .entry(session.to_string())
            .or_insert_with(|| SessionProbe {
                session: session.to_string(),
                alive: false,
                last_output_ms: None,
                closed_ms: None,
            });
        probe.alive = false;
        probe.closed_ms.get_or_insert_with(epoch_ms_now);
    }

    /// Whether a Tentative of `session` is in launch at `now`, not stopped.
    pub fn in_launch(&self, session: &str, now: Instant) -> bool {
        self.launching.in_launch(session, now)
    }

    /// Whether the Runner's heartbeat is recent at `now`.
    pub fn fresh(&self, now: Instant) -> bool {
        self.last_beat
            .is_some_and(|beat| now.saturating_duration_since(beat) <= self.timeout)
    }

    /// Whether `session` is alive: `None` when the Runner's state is unknown
    /// (no heartbeat within the timeout), never a death. One whose stop the
    /// Runner confirmed is dead even then.
    pub fn alive(&self, session: &str, now: Instant) -> Option<bool> {
        let stop_confirmed = self
            .stops
            .get(session)
            .is_some_and(|stop| stop.confirmed && stop.stands(now, self.timeout));
        if stop_confirmed && !self.in_launch(session, now) {
            return Some(false);
        }
        if !self.fresh(now) {
            return None;
        }
        if self.in_launch(session, now) {
            return Some(true);
        }
        Some(self.sessions.get(session).is_some_and(|p| p.alive))
    }

    /// Whether the death of `session` is known at `now`: told by the Runner or
    /// done by the daemon, or the session missing from what the Runner
    /// reported on this link. Before that report, a session nothing was told
    /// of is neither [`Self::alive`] nor dead.
    pub fn known_dead(&self, session: &str, now: Instant) -> bool {
        self.alive(session, now) == Some(false)
            && (self.reported || self.sessions.contains_key(session))
    }

    /// The diagnostics of the Runner's machine, as its last report said
    /// them; `None` from a Runner that sends none.
    pub fn host(&self) -> Option<&HostDiagnostics> {
        self.host.as_ref()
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
        cache.report(vec![probe("s", true)], None, t0);
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(5)), Some(true));
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(11)), None);
        assert_eq!(cache.alive("gone", t0 + Duration::from_secs(11)), None);
    }

    #[test]
    fn a_session_missing_from_a_report_is_dead_with_its_closing_time() {
        let mut cache = ProbeCache::new(Duration::from_secs(10));
        let t0 = Instant::now();
        cache.report(vec![probe("a", true), probe("b", true)], None, t0);
        cache.report(vec![probe("a", true)], None, t0);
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
        cache.report(vec![before], None, now);
        assert_eq!(cache.alive("s", now), Some(true));
        cache.report(vec![], None, now);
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
        cache.report(vec![dead], None, t0 + Duration::from_secs(5));
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(5)), Some(false));
        // Then it no longer lists it: still dead.
        cache.report(vec![], None, t0 + Duration::from_secs(10));
        cache.report(vec![], None, t0 + Duration::from_secs(40));
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(40)), Some(false));
        assert!(cache.closed_at("s").is_some());
    }

    #[test]
    fn a_death_without_its_closing_time_counts_within_the_timeout() {
        let mut cache = ProbeCache::new(Duration::from_secs(30));
        let t0 = Instant::now();
        cache.launched("s");
        cache.report(vec![probe("s", false)], None, t0);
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
    fn a_session_in_launch_is_alive_whatever_the_reports_say_until_answered() {
        let mut cache = ProbeCache::new(Duration::from_secs(10));
        let t0 = Instant::now();
        cache.beat(t0);
        // The previous Tentative of the same iteration died.
        cache.report(vec![probe("s", false)], None, t0);
        cache.launching("s", 1, t0 + Duration::from_secs(60));
        assert_eq!(cache.alive("s", t0), Some(true));
        // Reports come while the Runner creates it: none lists it.
        cache.report(vec![], None, t0 + Duration::from_secs(5));
        cache.report(vec![], None, t0 + Duration::from_secs(25));
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(25)), Some(true));
        // A late heartbeat is still unknown, never a death.
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(40)), None);
        assert!(cache.launch_answered("s", 1, true));
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(25)), Some(true));
    }

    #[test]
    fn a_launch_never_answered_ends_with_its_bound() {
        let mut cache = ProbeCache::new(Duration::from_secs(30));
        let t0 = Instant::now();
        cache.beat(t0);
        cache.launching("s", 1, t0 + Duration::from_secs(10));
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(9)), Some(true));
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(11)), Some(false));
    }

    #[test]
    fn the_answer_of_a_replaced_tentative_leaves_the_next_one_in_launch() {
        let mut cache = ProbeCache::new(Duration::from_secs(30));
        let t0 = Instant::now();
        let until = t0 + Duration::from_secs(60);
        cache.beat(t0);
        cache.launching("s", 1, until);
        // A restart: the kill of Tentative 1, then the launch of Tentative 2.
        cache.killed("s");
        cache.launching("s", 2, until);
        assert_eq!(cache.alive("s", t0), Some(true));
        // Tentative 1 answers late, created: it does not live on, and is
        // stopped on its own Tentative; Tentative 2 is still in launch.
        assert!(!cache.launch_answered("s", 1, true));
        cache.stopped_tentative("s", 1);
        assert_eq!(cache.alive("s", t0), Some(true));
        assert!(cache.launch_answered("s", 2, true));
        assert_eq!(cache.alive("s", t0), Some(true));
    }

    #[test]
    fn a_failed_launch_ends_the_launch() {
        let mut cache = ProbeCache::new(Duration::from_secs(10));
        let t0 = Instant::now();
        cache.beat(t0);
        cache.launching("s", 1, t0 + Duration::from_secs(60));
        assert!(!cache.launch_answered("s", 1, false));
        assert_eq!(cache.alive("s", t0), Some(false));
    }

    #[test]
    fn a_session_stopped_while_it_launched_does_not_live_on_at_the_answer() {
        let mut cache = ProbeCache::new(Duration::from_secs(10));
        let t0 = Instant::now();
        cache.beat(t0);
        cache.launching("s", 1, t0 + Duration::from_secs(60));
        cache.killed("s");
        assert_eq!(cache.alive("s", t0), Some(false));
        // Marked again by the send of its launch: still stopped.
        cache.launching("s", 1, t0 + Duration::from_secs(60));
        assert!(!cache.launch_answered("s", 1, true));
        assert_eq!(cache.alive("s", t0), Some(false));
    }

    /// A cache (timeout 10 s) that knows `s` alive at the instant returned.
    fn with_a_live_session() -> (ProbeCache, Instant) {
        let mut cache = ProbeCache::new(Duration::from_secs(10));
        let t0 = Instant::now();
        cache.report(vec![probe("s", true)], None, t0);
        (cache, t0)
    }

    #[test]
    fn a_report_read_while_the_session_is_being_stopped_does_not_bring_it_back() {
        let (mut cache, t0) = with_a_live_session();
        cache.stopping("s", t0);
        cache.report(vec![probe("s", true), probe("other", true)], None, t0);
        assert_eq!(cache.alive("s", t0), Some(false));
        assert_eq!(cache.alive("other", t0), Some(true));
        assert!(cache.closed_at("s").is_some());
    }

    #[test]
    fn a_report_read_after_the_confirmed_stop_does_not_bring_the_session_back() {
        let (mut cache, t0) = with_a_live_session();
        cache.stopping("s", t0);
        cache.stop_answered("s", true, t0);
        cache.report(vec![probe("s", true)], None, t0);
        assert_eq!(cache.alive("s", t0), Some(false));
        // Its death, reported then, still counts.
        let mut dead = probe("s", false);
        dead.closed_ms = Some(2_000);
        cache.report(vec![dead], None, t0);
        assert_eq!(cache.closed_at("s"), Some(from_epoch_ms(2_000)));
    }

    #[test]
    fn a_session_whose_stop_is_confirmed_is_dead_even_with_a_late_heartbeat() {
        let (mut cache, t0) = with_a_live_session();
        cache.stopping("s", t0 + Duration::from_secs(9));
        let late = t0 + Duration::from_secs(12);
        assert_eq!(cache.alive("s", late), None);
        cache.stop_answered("s", true, late);
        assert_eq!(cache.alive("s", late), Some(false));
        assert_eq!(cache.alive("other", late), None);
    }

    #[test]
    fn a_stop_the_runner_never_confirmed_proves_nothing() {
        let (mut cache, t0) = with_a_live_session();
        cache.stopping("s", t0);
        cache.stop_answered("s", false, t0);
        assert_eq!(cache.alive("s", t0 + Duration::from_secs(11)), None);
        cache.report(vec![probe("s", true)], None, t0);
        assert_eq!(cache.alive("s", t0), Some(true));
    }

    #[test]
    fn a_session_launched_again_after_its_stop_is_believed() {
        let (mut cache, t0) = with_a_live_session();
        cache.stopping("s", t0);
        cache.stop_answered("s", true, t0);
        cache.launching("s", 2, t0 + Duration::from_secs(60));
        assert_eq!(cache.alive("s", t0), Some(true));
        cache.report(vec![probe("s", true)], None, t0);
        assert_eq!(cache.alive("s", t0), Some(true));
        assert!(cache.launch_answered("s", 2, true));
        assert_eq!(cache.alive("s", t0), Some(true));
        // An answer to the stop read this late hides nothing either.
        cache.stop_answered("s", true, t0);
        cache.report(vec![probe("s", true)], None, t0);
        assert_eq!(cache.alive("s", t0), Some(true));
    }

    #[test]
    fn a_confirmed_stop_holds_for_the_timeout_and_an_unanswered_one_until_its_answer() {
        let past = Duration::from_secs(11);
        let (mut cache, t0) = with_a_live_session();
        cache.stopping("s", t0);
        // The stop waits behind a launch, longer than the timeout.
        cache.report(vec![probe("s", true)], None, t0 + past);
        cache.report(vec![probe("s", true)], None, t0 + past * 2);
        assert_eq!(cache.alive("s", t0 + past * 2), Some(false));
        // Its age counts from its confirmation.
        let confirmed = t0 + past * 2;
        cache.stop_answered("s", true, confirmed);
        let within = confirmed + Duration::from_secs(9);
        cache.report(vec![probe("s", true)], None, within);
        assert_eq!(cache.alive("s", within), Some(false));
        cache.report(vec![probe("s", true)], None, confirmed + past);
        assert_eq!(cache.alive("s", confirmed + past), Some(true));
    }

    #[test]
    fn the_late_answer_of_a_stopped_tentative_does_not_hide_the_next_one() {
        let mut cache = ProbeCache::new(Duration::from_secs(30));
        let t0 = Instant::now();
        let until = t0 + Duration::from_secs(60);
        cache.beat(t0);
        cache.launching("s", 1, until);
        cache.stopping("s", t0);
        cache.stop_answered("s", true, t0);
        cache.launching("s", 2, until);
        assert!(cache.launch_answered("s", 2, true));
        // Tentative 1 answers only now, then is stopped on its own number.
        assert!(!cache.launch_answered("s", 1, true));
        cache.stopped_tentative("s", 1);
        cache.report(vec![probe("s", true)], None, t0);
        assert_eq!(cache.alive("s", t0), Some(true));
    }

    #[test]
    fn a_session_the_opening_declares_is_alive_until_a_report_omits_it() {
        let mut cache = ProbeCache::new(Duration::from_secs(10));
        let t0 = Instant::now();
        cache.opening();
        cache.opened(t0, ["s"]);
        assert_eq!(cache.alive("s", t0), Some(true));
        assert!(!cache.known_dead("s", t0));
        // Nothing was told of this one: neither alive nor dead.
        assert_eq!(cache.alive("other", t0), Some(false));
        assert!(!cache.known_dead("other", t0));
        cache.beat(t0);
        assert!(!cache.known_dead("other", t0), "a heartbeat tells nothing");
        cache.report(vec![], None, t0);
        assert!(cache.known_dead("s", t0));
        assert!(cache.known_dead("other", t0));
        // Another link: what is not known of it yet is no death again.
        cache.opening();
        cache.opened(t0, []);
        assert!(!cache.known_dead("other", t0));
        assert!(cache.known_dead("s", t0), "its death was told");
        assert!(!cache.known_dead("s", t0 + Duration::from_secs(11)));
    }

    #[test]
    fn a_report_read_during_the_opening_wins_over_what_the_welcome_declares() {
        let mut cache = ProbeCache::new(Duration::from_secs(10));
        let t0 = Instant::now();
        cache.opening();
        cache.report(vec![probe("a", true)], None, t0);
        cache.opened(t0, ["a", "s"]);
        assert_eq!(cache.alive("a", t0), Some(true));
        assert!(cache.known_dead("s", t0), "it died after the Welcome");
    }

    #[test]
    fn a_welcome_does_not_bring_back_a_session_the_daemon_stopped() {
        let (mut cache, t0) = with_a_live_session();
        cache.stopping("s", t0);
        cache.stop_answered("s", true, t0);
        cache.opening();
        cache.opened(t0, ["s"]);
        assert!(cache.known_dead("s", t0));
        // Past the timeout, no Welcome written before the stop is on its way.
        let later = t0 + Duration::from_secs(11);
        cache.opening();
        cache.opened(later, ["s"]);
        assert_eq!(cache.alive("s", later), Some(true));
    }

    #[test]
    fn a_death_told_before_the_first_report_is_kept_for_an_unknown_session() {
        let mut cache = ProbeCache::new(Duration::from_secs(10));
        let t0 = Instant::now();
        cache.opening();
        cache.opened(t0, []);
        assert!(!cache.known_dead("s", t0));
        // The inventory says it is gone.
        cache.killed("s");
        assert!(cache.known_dead("s", t0));
        assert!(cache.closed_at("s").is_some());
    }

    #[test]
    fn the_diagnostics_of_the_machine_are_the_last_report_s() {
        let mut cache = ProbeCache::new(Duration::from_secs(10));
        let t0 = Instant::now();
        let host = HostDiagnostics {
            mem_available_kb: Some(2048),
            swap_free_kb: Some(0),
            tmux_server_alive: Some(true),
        };
        cache.report(vec![], Some(host.clone()), t0);
        assert_eq!(cache.host(), Some(&host));
        // A Runner that sends none has none: never the daemon's.
        cache.report(vec![], None, t0);
        assert_eq!(cache.host(), None);
    }

    #[test]
    fn a_runner_never_heard_from_is_unknown() {
        let cache = ProbeCache::new(Duration::from_secs(10));
        assert_eq!(cache.alive("s", Instant::now()), None);
    }
}
