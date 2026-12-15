//! How `pdo run wait` rides out a lost daemon (CORE-558): the pure decision
//! of its long-poll loop, the I/O staying in the CLI adapter.
//!
//! A *transient* failure (a transport error, or a 502/503/504 from a proxy in
//! front of a restarting daemon) is retried with a capped, growing delay,
//! keeping the `since` the daemon echoed, until `--timeout` elapses. Any other
//! non-2xx answer is a *verdict* and ends the call. The daemon *never answered*
//! when the very first request cannot connect: that ends the call at once, so a
//! wrong `PDO_DAEMON_URL` fails fast.

use std::time::{Duration, Instant};

/// The first retry delay; it doubles on every consecutive failure.
pub const BACKOFF_BASE: Duration = Duration::from_secs(2);
/// The longest delay between two reconnection attempts.
pub const BACKOFF_CAP: Duration = Duration::from_secs(30);

/// Exit code of an elapsed `--timeout` once the daemon answered (ADR-0069 §3).
/// Not a failure: the agent loops and calls again.
pub const EXIT_TIMEOUT: u8 = 2;
/// Exit code of a daemon that never answered.
const EXIT_UNREACHABLE: u8 = 1;

/// The delay before the reconnection attempt that follows `failures`
/// consecutive failures (`failures >= 1`): 2, 4, 8, 16, then 30 s.
pub fn backoff(failures: u32) -> Duration {
    let exp = failures.saturating_sub(1).min(5);
    (BACKOFF_BASE * 2u32.pow(exp)).min(BACKOFF_CAP)
}

/// What an HTTP status means to the loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusClass {
    /// 2xx: read the body.
    Success,
    /// 502/503/504: the daemon behind a proxy is restarting; retry.
    Transient,
    /// Any other status: the daemon's refusal, the call ends with exit 1. A
    /// 500 stays a verdict, so a daemon bug cannot loop forever.
    Verdict,
}

pub fn classify_status(status: u16) -> StatusClass {
    match status {
        200..=299 => StatusClass::Success,
        502..=504 => StatusClass::Transient,
        _ => StatusClass::Verdict,
    }
}

/// The outcome of one long-poll that did not settle anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attempt {
    /// The daemon answered its server-side timeout, echoing `since` (its clock).
    TimedOut { since: Option<String> },
    /// The request failed on its way (transport error, 502/503/504).
    Transient,
    /// The request could not even connect.
    ConnectFailed,
}

/// What the loop does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// Poll again at once.
    Poll,
    /// Sleep `after`, then poll again with the same `since`.
    Retry { after: Duration },
    /// End the call with this exit code.
    Exit(u8),
}

/// The state the long-poll loop carries from one request to the next.
#[derive(Debug, Clone)]
pub struct WaitLoop {
    since: Option<String>,
    /// The client's clock just before the first request. Sent only when the
    /// daemon has not echoed its own `since` yet and the first request is over:
    /// otherwise the daemon would start its window at the retry and miss a
    /// child that settled during the outage. The CLI and the daemon share the
    /// host, so the skew is negligible, and the daemon's `since` replaces it as
    /// soon as it answers.
    fallback_since: String,
    answered_once: bool,
    failures: u32,
    deadline: Option<Instant>,
}

impl WaitLoop {
    pub fn new(fallback_since: String, deadline: Option<Instant>) -> Self {
        Self {
            since: None,
            fallback_since,
            answered_once: false,
            failures: 0,
            deadline,
        }
    }

    /// The `since` to send on the next request.
    pub fn since(&self) -> Option<&str> {
        match &self.since {
            Some(s) => Some(s),
            None if self.failures > 0 || self.answered_once => Some(&self.fallback_since),
            None => None,
        }
    }

    pub fn failures(&self) -> u32 {
        self.failures
    }

    /// Whether a connection failure now is the daemon that *never answered*.
    fn is_first_contact(&self) -> bool {
        !self.answered_once && self.failures == 0
    }

    /// Before a request: the server-side wait to ask for (capped by
    /// `server_max`), or the exit code when `--timeout` already elapsed.
    pub fn before_poll(&self, now: Instant, server_max: u64) -> Result<u64, u8> {
        let Some(d) = self.deadline else {
            return Ok(server_max);
        };
        let remaining = d.saturating_duration_since(now);
        if remaining.is_zero() {
            if self.answered_once {
                return Err(EXIT_TIMEOUT);
            }
            if self.failures > 0 {
                return Err(EXIT_UNREACHABLE);
            }
        }
        Ok(server_max.min(remaining.as_secs().max(1)))
    }

    /// A successful answer: resets the backoff and keeps the daemon's `since`.
    fn answered(&mut self, since: Option<String>) {
        self.answered_once = true;
        self.failures = 0;
        if since.is_some() {
            self.since = since;
        }
    }

    /// After a request that settled nothing: what to do next.
    pub fn step(&mut self, attempt: Attempt, now: Instant) -> Next {
        match attempt {
            Attempt::TimedOut { since } => {
                self.answered(since);
                match self.deadline {
                    Some(d) if now >= d => Next::Exit(EXIT_TIMEOUT),
                    _ => Next::Poll,
                }
            }
            Attempt::ConnectFailed if self.is_first_contact() => Next::Exit(EXIT_UNREACHABLE),
            Attempt::ConnectFailed | Attempt::Transient => {
                self.failures += 1;
                let delay = backoff(self.failures);
                match self.deadline {
                    None => Next::Retry { after: delay },
                    Some(d) => {
                        let remaining = d.saturating_duration_since(now);
                        if remaining.is_zero() {
                            Next::Exit(if self.answered_once {
                                EXIT_TIMEOUT
                            } else {
                                EXIT_UNREACHABLE
                            })
                        } else {
                            Next::Retry {
                                after: delay.min(remaining),
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: &str = "2026-12-15T10:00:00.000Z";
    const CLIENT: &str = "2026-12-15T09:59:59.000Z";

    fn answered(deadline: Option<Instant>) -> WaitLoop {
        let mut w = WaitLoop::new(CLIENT.into(), deadline);
        assert_eq!(
            w.step(
                Attempt::TimedOut {
                    since: Some(T0.into())
                },
                Instant::now()
            ),
            Next::Poll
        );
        w
    }

    #[test]
    fn backoff_grows_then_caps() {
        let secs: Vec<u64> = (1..=8).map(|f| backoff(f).as_secs()).collect();
        assert_eq!(secs, [2, 4, 8, 16, 30, 30, 30, 30]);
        assert_eq!(backoff(u32::MAX), BACKOFF_CAP);
    }

    #[test]
    fn a_transient_error_after_an_answer_retries_with_the_same_since() {
        let mut w = answered(None);
        assert_eq!(w.since(), Some(T0));
        for (n, secs) in [(1, 2), (2, 4)] {
            assert_eq!(
                w.step(Attempt::Transient, Instant::now()),
                Next::Retry {
                    after: Duration::from_secs(secs)
                }
            );
            assert_eq!(w.failures(), n);
            assert_eq!(w.since(), Some(T0));
        }
        // A refused connection mid-wait (the daemon restarting) is a retry too.
        assert!(matches!(
            w.step(Attempt::ConnectFailed, Instant::now()),
            Next::Retry { .. }
        ));
        assert_eq!(w.since(), Some(T0));
    }

    #[test]
    fn a_refused_first_connection_exits_1() {
        let mut w = WaitLoop::new(CLIENT.into(), None);
        assert!(w.is_first_contact());
        assert_eq!(
            w.step(Attempt::ConnectFailed, Instant::now()),
            Next::Exit(1)
        );
    }

    #[test]
    fn a_first_call_that_times_out_retries_with_the_client_fallback_since() {
        let mut w = WaitLoop::new(CLIENT.into(), None);
        assert_eq!(w.since(), None, "the first call lets the daemon date it");
        assert!(matches!(
            w.step(Attempt::Transient, Instant::now()),
            Next::Retry { .. }
        ));
        assert_eq!(w.since(), Some(CLIENT));
        // Not the first contact any more: a refused connection now retries.
        assert!(matches!(
            w.step(Attempt::ConnectFailed, Instant::now()),
            Next::Retry { .. }
        ));
        // The daemon's own `since` replaces the fallback as soon as it answers.
        w.step(
            Attempt::TimedOut {
                since: Some(T0.into()),
            },
            Instant::now(),
        );
        assert_eq!(w.since(), Some(T0));
    }

    #[test]
    fn an_answer_without_since_keeps_the_client_fallback() {
        let mut w = WaitLoop::new(CLIENT.into(), None);
        w.step(Attempt::TimedOut { since: None }, Instant::now());
        assert_eq!(w.since(), Some(CLIENT));
    }

    #[test]
    fn the_deadline_during_retries_exits_2_after_an_answer_and_1_before() {
        let now = Instant::now();
        let mut w = answered(Some(now + Duration::from_secs(60)));
        let later = now + Duration::from_secs(61);
        assert_eq!(w.step(Attempt::Transient, later), Next::Exit(2));
        assert_eq!(w.before_poll(later, 25), Err(2));

        let mut w = WaitLoop::new(CLIENT.into(), Some(now + Duration::from_secs(60)));
        assert!(matches!(
            w.step(Attempt::Transient, now),
            Next::Retry { .. }
        ));
        assert_eq!(w.before_poll(later, 25), Err(1));
        assert_eq!(w.step(Attempt::Transient, later), Next::Exit(1));
    }

    #[test]
    fn the_first_poll_goes_out_even_with_a_zero_timeout() {
        let now = Instant::now();
        let w = WaitLoop::new(CLIENT.into(), Some(now));
        assert_eq!(w.before_poll(now, 25), Ok(1));
        assert_eq!(
            WaitLoop::new(CLIENT.into(), None).before_poll(now, 25),
            Ok(25)
        );
    }

    #[test]
    fn the_retry_sleep_never_overshoots_the_deadline() {
        let now = Instant::now();
        let mut w = answered(Some(now + Duration::from_secs(3)));
        for _ in 0..3 {
            w.step(Attempt::Transient, now);
        }
        // Backoff would be 8 s; 3 s are left.
        assert_eq!(
            w.step(Attempt::Transient, now),
            Next::Retry {
                after: Duration::from_secs(3)
            }
        );
    }

    #[test]
    fn a_4xx_or_500_is_a_verdict_and_502_503_504_are_transient() {
        for s in [200, 204] {
            assert_eq!(classify_status(s), StatusClass::Success);
        }
        for s in [400, 401, 403, 404, 409, 500, 501, 505] {
            assert_eq!(classify_status(s), StatusClass::Verdict, "{s}");
        }
        for s in [502, 503, 504] {
            assert_eq!(classify_status(s), StatusClass::Transient, "{s}");
        }
    }

    #[test]
    fn a_success_after_failures_resets_the_backoff() {
        let mut w = answered(None);
        for _ in 0..3 {
            w.step(Attempt::Transient, Instant::now());
        }
        assert_eq!(w.failures(), 3);
        assert_eq!(
            w.step(Attempt::TimedOut { since: None }, Instant::now()),
            Next::Poll
        );
        assert_eq!(w.failures(), 0);
        assert_eq!(w.since(), Some(T0), "a missing since keeps the last one");
        assert_eq!(
            w.step(Attempt::Transient, Instant::now()),
            Next::Retry {
                after: BACKOFF_BASE
            }
        );
    }
}
