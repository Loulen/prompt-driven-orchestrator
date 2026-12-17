//! The pure rules of the entry to a mount de port (ADR draft « un mount de
//! port à sa propre origine », point 5): PDO, which holds the person's
//! session, issues a one-use ticket; the mount's origin trades it for its own
//! cookie, `__pdo_mount`, and keeps a session the daemon holds in memory. The
//! Droits of a session are judged again once [`RIGHTS_KEPT`] has passed, and
//! unmounting forgets every session of the mount.
//!
//! The clock is the caller's: every rule takes `now`.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use pdo_kernel::Actor;

pub use super::port_proxy::MOUNT_COOKIE;

/// How long a ticket may be traded for a cookie.
pub const TICKET_TTL: Duration = Duration::from_secs(60);
/// How long a session (its cookie) lasts.
pub const SESSION_TTL: Duration = Duration::from_secs(8 * 3600);
/// How long a session's Droits are trusted before they are judged again.
pub const RIGHTS_KEPT: Duration = Duration::from_secs(60);
/// The most tickets, and the most sessions, one Actor holds on one mount: a
/// script looping on the entry link evicts its own oldest, never grows the
/// daemon's memory.
pub const MAX_PER_HOLDER: usize = 16;
/// The path of a mount's origin that trades a ticket for a cookie. PDO's own:
/// it never reaches the app.
pub const ENTER_PATH: &str = "/__pdo/enter";
/// The path the cookie just set is checked at, before the app: a browser that
/// did not keep it (a frame of another site) reads why, instead of going back
/// through PDO for ever. PDO's own: it never reaches the app.
pub const CHECK_PATH: &str = "/__pdo/check";

/// One mount de port, as it was when the ticket or the session was given: a
/// namesake mounted again later is another mount.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MountKey {
    pub name: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
struct Ticket {
    actor: Actor,
    mount: MountKey,
    to: String,
    expires: Instant,
}

#[derive(Debug, Clone)]
struct Session {
    actor: Actor,
    mount: MountKey,
    expires: Instant,
    judged_at: Instant,
}

/// What a ticket was traded for: who, and where to go on the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redeemed {
    pub actor: Actor,
    pub to: String,
}

/// What a session cookie is worth on a mount.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionCheck {
    /// A live session, its Droits judged less than [`RIGHTS_KEPT`] ago.
    Valid,
    /// A live session whose Droits must be judged again, for this Actor.
    Judge(Actor),
    /// No session: unknown, expired, or another mount's.
    Missing,
}

/// The tickets and the sessions of every mount de port.
#[derive(Debug, Default)]
pub struct MountAccess {
    tickets: HashMap<String, Ticket>,
    sessions: HashMap<String, Session>,
}

impl MountAccess {
    /// Keep the ticket `token` for `actor` on `mount`, going to `to`.
    pub fn issue(
        &mut self,
        token: String,
        actor: Actor,
        mount: MountKey,
        to: String,
        now: Instant,
    ) {
        self.prune(now);
        evict_oldest(&mut self.tickets, &actor, &mount, |t| {
            (&t.actor, &t.mount, t.expires)
        });
        let expires = now + TICKET_TTL;
        self.tickets.insert(
            token,
            Ticket {
                actor,
                mount,
                to,
                expires,
            },
        );
    }

    /// Trade the ticket `token` on `mount`: once only, before it expires, on
    /// the mount it was issued for. Whatever the answer, the ticket is gone.
    pub fn redeem(&mut self, token: &str, mount: &MountKey, now: Instant) -> Option<Redeemed> {
        let ticket = self.tickets.remove(token)?;
        (ticket.mount == *mount && now < ticket.expires).then_some(Redeemed {
            actor: ticket.actor,
            to: ticket.to,
        })
    }

    /// Open the session `token` for `actor` on `mount`, its Droits just judged.
    pub fn open_session(&mut self, token: String, actor: Actor, mount: MountKey, now: Instant) {
        self.prune(now);
        evict_oldest(&mut self.sessions, &actor, &mount, |s| {
            (&s.actor, &s.mount, s.expires)
        });
        let expires = now + SESSION_TTL;
        self.sessions.insert(
            token,
            Session {
                actor,
                mount,
                expires,
                judged_at: now,
            },
        );
    }

    /// What the cookie `token` is worth on `mount`, its Droits trusted for
    /// `rights_kept` ([`RIGHTS_KEPT`]). An expired session is forgotten.
    pub fn check(
        &mut self,
        token: &str,
        mount: &MountKey,
        now: Instant,
        rights_kept: Duration,
    ) -> SessionCheck {
        let Some(session) = self.sessions.get(token) else {
            return SessionCheck::Missing;
        };
        if now >= session.expires {
            self.sessions.remove(token);
            return SessionCheck::Missing;
        }
        if session.mount != *mount {
            return SessionCheck::Missing;
        }
        if now.duration_since(session.judged_at) >= rights_kept {
            return SessionCheck::Judge(session.actor.clone());
        }
        SessionCheck::Valid
    }

    /// The Droits of the session `token` were judged again at `now`, granted.
    pub fn judged(&mut self, token: &str, now: Instant) {
        if let Some(session) = self.sessions.get_mut(token) {
            session.judged_at = now;
        }
    }

    /// End the session `token` (its Droits were refused).
    pub fn end(&mut self, token: &str) {
        self.sessions.remove(token);
    }

    /// Forget every ticket and session of the mount `name` (unmounted).
    pub fn forget(&mut self, name: &str) {
        self.tickets.retain(|_, ticket| ticket.mount.name != name);
        self.sessions
            .retain(|_, session| session.mount.name != name);
    }

    /// How many sessions are held (live or not yet pruned).
    pub fn sessions(&self) -> usize {
        self.sessions.len()
    }

    /// Drop what expired.
    fn prune(&mut self, now: Instant) {
        self.tickets.retain(|_, ticket| now < ticket.expires);
        self.sessions.retain(|_, session| now < session.expires);
    }
}

/// Make room for one more entry of `actor` on `mount` in `entries`: past
/// [`MAX_PER_HOLDER`], the one that expires first goes.
fn evict_oldest<T>(
    entries: &mut HashMap<String, T>,
    actor: &Actor,
    mount: &MountKey,
    of: impl Fn(&T) -> (&Actor, &MountKey, Instant),
) {
    let mut held: Vec<(Instant, String)> = entries
        .iter()
        .filter(|(_, entry)| {
            let (holder, on, _) = of(entry);
            holder == actor && on == mount
        })
        .map(|(token, entry)| (of(entry).2, token.clone()))
        .collect();
    if held.len() < MAX_PER_HOLDER {
        return;
    }
    held.sort();
    for (_, token) in held.iter().take(held.len() + 1 - MAX_PER_HOLDER) {
        entries.remove(token);
    }
}

/// Where a ticket may send its bearer on the app: a path of the mount's
/// origin, `/` by default. `None` for anything else (an absolute or
/// scheme-relative URL, a backslash, a control character): no open
/// redirection.
pub fn relative_target(to: Option<&str>) -> Option<String> {
    let to = match to {
        None => return Some("/".to_string()),
        Some("") => return Some("/".to_string()),
        Some(to) => to,
    };
    let safe = to.starts_with('/')
        && !to.starts_with("//")
        && !to.contains('\\')
        && !to.chars().any(char::is_control);
    safe.then(|| to.to_string())
}

/// Every value of the mount's cookie among `Cookie` headers, in order. A
/// neighbour mount may plant one with its `Domain` that comes first: each is
/// tried.
pub fn mount_cookies<'a>(cookie_headers: &[&'a str]) -> Vec<&'a str> {
    cookie_headers
        .iter()
        .flat_map(|header| header.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter(|(name, _)| name.trim() == MOUNT_COOKIE)
        .map(|(_, value)| value.trim())
        .filter(|value| !value.is_empty())
        .collect()
}

/// The `Set-Cookie` of a session: opaque, host-only (no `Domain`), HttpOnly,
/// `Secure` when PDO is reached in https, SameSite=Lax, [`SESSION_TTL`].
pub fn session_cookie(token: &str, secure: bool) -> String {
    let secure = if secure { "; Secure" } else { "" };
    format!(
        "{MOUNT_COOKIE}={token}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax{secure}",
        SESSION_TTL.as_secs()
    )
}

/// Where PDO sends a person to enter the mount de port `name`:
/// `<Public URL>/pages/<name>/open`, with `to` when there is one.
pub fn open_url(public_url: &str, name: &str, to: Option<&str>) -> String {
    let base = format!("{}/pages/{name}/open", public_url.trim_end_matches('/'));
    match to {
        Some(to) if to != "/" => format!("{base}?to={}", query_encoded(to)),
        _ => base,
    }
}

/// Where the ticket is traded: `<mount origin>/__pdo/enter?ticket=…&to=…`.
pub fn enter_url(mount_origin: &str, ticket: &str, to: &str) -> String {
    format!(
        "{}{ENTER_PATH}?ticket={}&to={}",
        mount_origin.trim_end_matches('/'),
        query_encoded(ticket),
        query_encoded(to)
    )
}

/// Where a session just opened goes first: `/__pdo/check?to=…&at=…`, at
/// the mount's origin, `at` the opening in seconds since the Unix epoch.
pub fn check_url(to: &str, at: u64) -> String {
    format!("{CHECK_PATH}?to={}&at={at}", query_encoded(to))
}

/// Whether a check without its cookie follows the opening at `at` closely
/// enough to blame the browser: a later one (a reload, a bookmark) is a
/// session gone, sent back through PDO. `at` is the client's to forge: it
/// only picks which answer is shown.
pub fn cookie_just_set(at: Option<u64>, now: u64) -> bool {
    at.is_some_and(|at| at <= now && now - at <= TICKET_TTL.as_secs())
}

/// `value` percent-encoded for a query component: the unreserved characters
/// kept, every other byte encoded.
fn query_encoded(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mount(name: &str, created_at: &str) -> MountKey {
        MountKey {
            name: name.into(),
            created_at: created_at.into(),
        }
    }

    #[test]
    fn a_ticket_is_traded_once_before_it_expires_on_its_own_mount_only() {
        let now = Instant::now();
        let demo = mount("demo", "t1");
        let mut access = MountAccess::default();
        access.issue(
            "a".into(),
            Actor::LocalOperator,
            demo.clone(),
            "/x".into(),
            now,
        );
        assert_eq!(
            access.redeem("a", &demo, now + Duration::from_secs(59)),
            Some(Redeemed {
                actor: Actor::LocalOperator,
                to: "/x".into()
            })
        );
        assert_eq!(access.redeem("a", &demo, now), None, "used once");

        access.issue(
            "b".into(),
            Actor::LocalOperator,
            demo.clone(),
            "/".into(),
            now,
        );
        assert_eq!(access.redeem("b", &demo, now + TICKET_TTL), None, "expired");

        access.issue(
            "c".into(),
            Actor::LocalOperator,
            demo.clone(),
            "/".into(),
            now,
        );
        assert_eq!(access.redeem("c", &mount("other", "t1"), now), None);
        assert_eq!(
            access.redeem("c", &demo, now),
            None,
            "spent on the wrong mount"
        );

        access.issue(
            "d".into(),
            Actor::LocalOperator,
            demo.clone(),
            "/".into(),
            now,
        );
        assert_eq!(
            access.redeem("d", &mount("demo", "t2"), now),
            None,
            "a namesake"
        );
    }

    #[test]
    fn a_session_is_judged_again_after_a_minute_and_ends_after_eight_hours() {
        let now = Instant::now();
        let demo = mount("demo", "t1");
        let mut access = MountAccess::default();
        access.open_session("s".into(), Actor::LocalOperator, demo.clone(), now);
        assert_eq!(
            access.check("s", &demo, now, RIGHTS_KEPT),
            SessionCheck::Valid
        );
        assert_eq!(
            access.check("s", &mount("demo", "t2"), now, RIGHTS_KEPT),
            SessionCheck::Missing
        );
        assert_eq!(
            access.check("nope", &demo, now, RIGHTS_KEPT),
            SessionCheck::Missing
        );
        let later = now + RIGHTS_KEPT;
        assert_eq!(
            access.check("s", &demo, later, RIGHTS_KEPT),
            SessionCheck::Judge(Actor::LocalOperator)
        );
        access.judged("s", later);
        assert_eq!(
            access.check("s", &demo, later, RIGHTS_KEPT),
            SessionCheck::Valid
        );
        assert_eq!(
            access.check("s", &demo, now + SESSION_TTL, RIGHTS_KEPT),
            SessionCheck::Missing
        );
        assert_eq!(access.sessions(), 0, "the expired session is forgotten");
    }

    #[test]
    fn unmounting_forgets_the_mount_s_tickets_and_sessions_only() {
        let now = Instant::now();
        let (demo, other) = (mount("demo", "t1"), mount("other", "t1"));
        let mut access = MountAccess::default();
        access.open_session("s1".into(), Actor::LocalOperator, demo.clone(), now);
        access.open_session("s2".into(), Actor::LocalOperator, other.clone(), now);
        access.issue(
            "t".into(),
            Actor::LocalOperator,
            demo.clone(),
            "/".into(),
            now,
        );
        access.forget("demo");
        assert_eq!(
            access.check("s1", &demo, now, RIGHTS_KEPT),
            SessionCheck::Missing
        );
        assert_eq!(access.redeem("t", &demo, now), None);
        assert_eq!(
            access.check("s2", &other, now, RIGHTS_KEPT),
            SessionCheck::Valid
        );
        access.end("s2");
        assert_eq!(
            access.check("s2", &other, now, RIGHTS_KEPT),
            SessionCheck::Missing
        );
    }

    #[test]
    fn one_holder_keeps_a_bounded_number_of_tickets_and_sessions_on_a_mount() {
        let now = Instant::now();
        let demo = mount("demo", "t1");
        let mut access = MountAccess::default();
        for i in 0..MAX_PER_HOLDER + 4 {
            let at = now + Duration::from_millis(i as u64);
            access.open_session(format!("s{i}"), Actor::LocalOperator, demo.clone(), at);
            access.issue(
                format!("t{i}"),
                Actor::LocalOperator,
                demo.clone(),
                "/".into(),
                at,
            );
        }
        access.open_session("other".into(), Actor::LocalOperator, mount("x", "t1"), now);
        assert_eq!(access.sessions(), MAX_PER_HOLDER + 1);
        assert_eq!(
            access.check("s0", &demo, now, RIGHTS_KEPT),
            SessionCheck::Missing
        );
        let last = format!("s{}", MAX_PER_HOLDER + 3);
        assert_eq!(
            access.check(&last, &demo, now, RIGHTS_KEPT),
            SessionCheck::Valid
        );
        assert_eq!(
            access.redeem("t0", &demo, now),
            None,
            "the oldest ticket went"
        );
        assert!(access.redeem("t19", &demo, now).is_some());
    }

    #[test]
    fn a_ticket_only_sends_to_a_path_of_the_app() {
        assert_eq!(relative_target(None).as_deref(), Some("/"));
        assert_eq!(relative_target(Some("")).as_deref(), Some("/"));
        assert_eq!(
            relative_target(Some("/a/b?c=1#d")).as_deref(),
            Some("/a/b?c=1#d")
        );
        for open in [
            "https://evil.test/",
            "//evil.test/",
            "/\\evil.test",
            "evil",
            "/a\nb",
            "javascript:alert(1)",
        ] {
            assert_eq!(relative_target(Some(open)), None, "{open}");
        }
    }

    #[test]
    fn the_cookie_is_read_among_the_others_and_set_host_only() {
        assert_eq!(
            mount_cookies(&["a=1; __pdo_mount=planted", "b=2; __pdo_mount=tok"]),
            ["planted", "tok"]
        );
        assert!(mount_cookies(&["a=1", "__pdo_mount="]).is_empty());
        assert!(mount_cookies(&[]).is_empty());
        let set = session_cookie("tok", true);
        assert_eq!(
            set,
            "__pdo_mount=tok; Path=/; Max-Age=28800; HttpOnly; SameSite=Lax; Secure"
        );
        assert!(!set.contains("Domain"));
        assert!(!session_cookie("tok", false).contains("Secure"));
    }

    #[test]
    fn the_links_carry_the_ticket_and_the_path_encoded() {
        assert_eq!(
            open_url("https://pdo.test/", "demo", Some("/a b?x=1&y")),
            "https://pdo.test/pages/demo/open?to=/a%20b%3Fx%3D1%26y"
        );
        assert_eq!(
            open_url("https://pdo.test", "demo", Some("/")),
            "https://pdo.test/pages/demo/open"
        );
        assert_eq!(
            enter_url("http://demo.pages.localhost:5172", "t0k", "/x?y=1"),
            "http://demo.pages.localhost:5172/__pdo/enter?ticket=t0k&to=/x%3Fy%3D1"
        );
        assert_eq!(check_url("/x?y=1", 7), "/__pdo/check?to=/x%3Fy%3D1&at=7");
    }

    #[test]
    fn only_a_check_right_after_the_opening_blames_the_browser() {
        assert!(cookie_just_set(Some(100), 100));
        assert!(cookie_just_set(Some(100), 160));
        assert!(!cookie_just_set(Some(100), 161), "a reload later");
        assert!(!cookie_just_set(Some(101), 100), "from the future");
        assert!(!cookie_just_set(None, 100));
    }
}
