//! The names of PDO's tmux sessions: how each kind is spelled, and how a name
//! is read back into its kind (the orphan sweep judges a session by its name).

use pdo_extension_api::{SessionKind, SessionRef};
use pdo_kernel::Actor;

/// Compute the per-daemon tmux socket name (`tmux -L <name>`) for a daemon
/// listening on `daemon_port`.
///
/// Each daemon scopes its tmux state to a private socket so that orphan
/// sweeps and `list` calls only see *its own* sessions. Two daemons running
/// on different ports therefore can't observe — or kill — each other's
/// sessions, even when both run as the same user on the same host.
///
/// This eliminates the failure mode where a sub-claude transitively spawns
/// its own `pdo daemon` (e.g. for an end-to-end test from a Tester
/// node): the new daemon's boot-time orphan sweep runs against an empty
/// event log and would otherwise call `tmux kill-session` on every
/// `pdo-*` session it finds on the system-default socket — collapsing
/// the parent daemon's running pipelines.
pub fn tmux_socket_name(daemon_port: u16) -> String {
    format!("pdo-{daemon_port}")
}

/// Session naming convention for NodeRuns.
pub fn node_session_name(run_id: &str, node_id: &str, iter: i64) -> String {
    format!("pdo-{run_id}-{node_id}-iter-{iter}")
}

/// The iteration of `session` when it is a session of node `node_id` of
/// `run_id` ([`node_session_name`]); `None` for any other session.
pub fn node_session_iter(session: &str, run_id: &str, node_id: &str) -> Option<i64> {
    let iter = session.strip_prefix(&format!("pdo-{run_id}-{node_id}-iter-"))?;
    // Digits only: `-1` or `+1` are no iteration a name was given.
    if iter.is_empty() || !iter.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    iter.parse().ok()
}

/// Session naming convention for the Pipeline Manager.
pub fn manager_session_name(run_id: &str) -> String {
    format!("pdo-mgr-{run_id}")
}

/// Session naming convention for an ad-hoc run shell (#316, ADR-0021).
///
/// One fixed name per Run so `POST /sessions/{run_id}/shell` is create-if-absent
/// (a second click re-attaches the same session). Parsed back out by
/// [`parse_session_name`] via the `shell-` prefix branch, mirroring `mgr-`.
pub fn shell_session_name(run_id: &str) -> String {
    format!("pdo-shell-{run_id}")
}

/// The prefix of every Agent de support's name, one per Actor: what its Actor
/// and the extensions know it by. Its tmux session is that of its Run.
pub const SUPPORT_SESSION_PREFIX: &str = "pdo-support-";

/// The Agent de support of `actor`: one per Actor, so `POST /sessions/support`
/// finds the one already open, and two Actors never share a conversation. The
/// local operator's ends with `operator`; any other Actor's with a stable
/// digest of the Actor, which tmux accepts whatever the extension's ids hold.
pub fn support_session_name_of(actor: &Actor) -> String {
    match actor {
        Actor::LocalOperator => format!("{SUPPORT_SESSION_PREFIX}operator"),
        other => format!("{SUPPORT_SESSION_PREFIX}{}", actor_digest(other)),
    }
}

/// `a` then a stable digest of `actor`, 16 hex digits.
fn actor_digest(actor: &Actor) -> String {
    let key = serde_json::to_string(actor).unwrap_or_default();
    format!("a{:016x}", fnv1a(key.as_bytes()))
}

/// Whether `name` is one a daemon before the Runs de session gave to a
/// session it held for an extension, and to its state folder: `pdo-hosted-`
/// then 12 hex digits. No session has such a name any more.
pub fn is_former_hosted_name(name: &str) -> bool {
    name.strip_prefix("pdo-hosted-")
        .is_some_and(|id| is_hex(id, 12))
}

/// Whether `name` is that of an Agent de support
/// ([`support_session_name_of`]). A daemon before the Runs de session gave it
/// to its tmux session too, and to its working folder.
pub fn is_support_name(name: &str) -> bool {
    name.strip_prefix(SUPPORT_SESSION_PREFIX)
        .is_some_and(|of| of == "operator" || of.strip_prefix('a').is_some_and(|id| is_hex(id, 16)))
}

fn is_hex(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The one node of a Run de session: reserved, so that a session's name says
/// it is one.
pub const HOSTED_NODE: &str = "__session__";

/// The session of the Run de session `run_id`: the same at each relaunch,
/// what its extension and its terminal know it by.
pub fn session_run_session_name(run_id: &str) -> String {
    node_session_name(run_id, HOSTED_NODE, 1)
}

/// The Run de session whose session is named `session`; `None` for any other
/// session.
pub fn session_run_of(session: &str) -> Option<String> {
    match parse_session_name(session)? {
        ParsedSession::NodeRun {
            run_id, node_id, ..
        } if node_id == HOSTED_NODE => Some(run_id),
        _ => None,
    }
}

/// Whether `session` is that of a Run de session.
pub fn is_hosted_session(session: &str) -> bool {
    session_run_of(session).is_some()
}

/// FNV-1a, 64 bits: a digest that stays the same from one build to the next,
/// unlike the standard library's hasher.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The session `name`, as the extensions see it ([`SessionRef`]); `None` for a
/// name PDO does not give.
pub fn session_ref(name: &str) -> Option<SessionRef> {
    Some(match parse_session_name(name)? {
        _ if is_hosted_session(name) => SessionRef::new(name, SessionKind::Hosted),
        ParsedSession::NodeRun {
            run_id,
            node_id,
            iter,
        } => SessionRef::new(name, SessionKind::Node)
            .in_run(run_id)
            .of_node(node_id, iter),
        ParsedSession::Manager { run_id } => {
            SessionRef::new(name, SessionKind::Manager).in_run(run_id)
        }
        ParsedSession::Shell { run_id } => SessionRef::new(name, SessionKind::Shell).in_run(run_id),
    })
}

/// Parsed components of a `pdo-*` session name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedSession {
    NodeRun {
        run_id: String,
        node_id: String,
        iter: i64,
    },
    Manager {
        run_id: String,
    },
    /// Ad-hoc run shell `pdo-shell-<run_id>` (#316 / ADR-0021).
    Shell {
        run_id: String,
    },
}

impl ParsedSession {
    /// The Run the session belongs to.
    pub fn run_id(&self) -> &str {
        match self {
            ParsedSession::NodeRun { run_id, .. }
            | ParsedSession::Manager { run_id }
            | ParsedSession::Shell { run_id } => run_id,
        }
    }
}

/// Parse a session name like `pdo-<run_id>-<node_id>-iter-<N>` or
/// `pdo-mgr-<run_id>`. Returns `None` for unrecognised formats.
pub fn parse_session_name(name: &str) -> Option<ParsedSession> {
    let rest = name.strip_prefix("pdo-")?;

    if let Some(run_id) = rest.strip_prefix("mgr-") {
        if !run_id.is_empty() {
            return Some(ParsedSession::Manager {
                run_id: run_id.to_string(),
            });
        }
        return None;
    }

    // #316: `pdo-shell-<run_id>` — parsed BEFORE the `-iter-` split (a shell name
    // has no `-iter-` suffix, so it would otherwise return None and be killed as
    // "unrecognised" by the orphan sweep).
    if let Some(run_id) = rest.strip_prefix("shell-") {
        if !run_id.is_empty() {
            return Some(ParsedSession::Shell {
                run_id: run_id.to_string(),
            });
        }
        return None;
    }

    // run_id contains dashes (e.g. 20260506-143000-a3f1b2c), so we split on
    // the last "-iter-" to isolate the iter suffix first.
    let iter_sep = rest.rfind("-iter-")?;
    let before_iter = &rest[..iter_sep];
    let iter_str = &rest[iter_sep + 6..];
    let iter: i64 = iter_str.parse().ok()?;

    // run_id format: YYYYMMDD-HHMMSS-<7hex> = 23 chars.
    // After that comes "-" then node_id.
    let bytes = before_iter.as_bytes();
    const RUN_ID_LEN: usize = 23; // 8 + 1 + 6 + 1 + 7
    if bytes.len() <= RUN_ID_LEN
        || bytes[8] != b'-'
        || bytes[15] != b'-'
        || bytes[RUN_ID_LEN] != b'-'
    {
        return None;
    }

    let run_id = &before_iter[..RUN_ID_LEN];
    let node_id = &before_iter[RUN_ID_LEN + 1..];

    if node_id.is_empty() {
        return None;
    }

    Some(ParsedSession::NodeRun {
        run_id: run_id.to_string(),
        node_id: node_id.to_string(),
        iter,
    })
}

/// The prompt file of a NodeRun, under its working directory's
/// `.pdo/prompts` (the launch writes it there).
pub fn prompt_file_name(node_id: &str, iter: i64) -> String {
    format!("{node_id}-iter-{iter}.md")
}

/// Where the daemon keeps the prompt a NodeRun on a Runner that does not
/// share its disk read (CORE-388): in the Run's folder (`run_dir`, wherever
/// the Racine des Runs put it, CORE-383), beside its worktree, never inside a
/// working directory (the mirror has no node sub-worktree).
pub fn mirrored_prompt_path(
    run_dir: &std::path::Path,
    node_id: &str,
    iter: i64,
) -> std::path::PathBuf {
    run_dir
        .join("prompts")
        .join(prompt_file_name(node_id, iter))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_session_name_reads_back_its_iteration_for_its_node_only() {
        let name = node_session_name("r-1", "n", 12);
        assert_eq!(node_session_iter(&name, "r-1", "n"), Some(12));
        // Another node, another Run, a node whose id only starts the same.
        assert_eq!(node_session_iter(&name, "r-1", "m"), None);
        assert_eq!(node_session_iter(&name, "r-2", "n"), None);
        assert_eq!(
            node_session_iter(&node_session_name("r-1", "n-x", 1), "r-1", "n"),
            None
        );
        assert_eq!(node_session_iter("pdo-r-1-n-iter-", "r-1", "n"), None);
        assert_eq!(node_session_iter("pdo-r-1-n-iter--1", "r-1", "n"), None);
        assert_eq!(
            node_session_iter(&manager_session_name("r-1"), "r-1", "n"),
            None
        );
    }

    #[test]
    fn the_session_of_a_session_run_is_hosted_and_names_its_run() {
        let run = "20260506-143000-a3f1b2c";
        let name = session_run_session_name(run);
        assert_eq!(session_run_of(&name).as_deref(), Some(run));
        assert!(is_hosted_session(&name));
        assert_eq!(
            session_ref(&name),
            Some(SessionRef::new(&name, SessionKind::Hosted))
        );
        let node = node_session_name(run, "solo", 1);
        assert!(!is_hosted_session(&node));
        assert_eq!(session_run_of(&node), None);
    }

    #[test]
    fn parse_node_session() {
        let name = "pdo-20260506-143000-a3f1b2c-solo-iter-1";
        let parsed = parse_session_name(name).unwrap();
        assert_eq!(
            parsed,
            ParsedSession::NodeRun {
                run_id: "20260506-143000-a3f1b2c".into(),
                node_id: "solo".into(),
                iter: 1,
            }
        );
    }

    #[test]
    fn parse_node_session_with_dashed_node_id() {
        let name = "pdo-20260506-143000-a3f1b2c-impl-worker-iter-3";
        let parsed = parse_session_name(name).unwrap();
        assert_eq!(
            parsed,
            ParsedSession::NodeRun {
                run_id: "20260506-143000-a3f1b2c".into(),
                node_id: "impl-worker".into(),
                iter: 3,
            }
        );
    }

    #[test]
    fn parse_manager_session() {
        let name = "pdo-mgr-20260506-143000-a3f1b2c";
        let parsed = parse_session_name(name).unwrap();
        assert_eq!(
            parsed,
            ParsedSession::Manager {
                run_id: "20260506-143000-a3f1b2c".into(),
            }
        );
    }

    #[test]
    fn parse_shell_session() {
        // #316: `pdo-shell-<run_id>` parses to a Shell variant, even though the
        // run_id itself contains dashes and no `-iter-` suffix.
        let name = "pdo-shell-20260506-143000-a3f1b2c";
        let parsed = parse_session_name(name).unwrap();
        assert_eq!(
            parsed,
            ParsedSession::Shell {
                run_id: "20260506-143000-a3f1b2c".into(),
            }
        );
    }

    /// CORE-536: the library assistant is gone. A `pdo-libassist-*` session a
    /// daemon inherits under a live tmux server reads as no name PDO gives, so
    /// the orphan sweep kills it as unrecognised.
    #[test]
    fn a_leftover_library_assistant_name_is_unrecognised() {
        assert!(parse_session_name("pdo-libassist-shared").is_none());
        assert!(parse_session_name("pdo-libassist-a0123456789abcdef").is_none());
        assert_eq!(session_ref("pdo-libassist-shared"), None);
    }

    #[test]
    fn parse_garbage_returns_none() {
        assert!(parse_session_name("foo-bar").is_none());
        assert!(parse_session_name("pdo-").is_none());
        assert!(parse_session_name("pdo-mgr-").is_none());
        assert!(parse_session_name("pdo-shell-").is_none());
    }

    /// Formatters and parser pinned as a **round trip**, not independently
    /// against literals (which is all `parse_*_session` / the naming tests do).
    /// Without this, a brand-new session kind whose formatter lands with no
    /// matching parser branch is silently reaped within 60 s, leaving one `info!`
    /// line as the only trace. This turns that into a red test.
    #[test]
    fn session_name_formatters_round_trip_through_the_parser() {
        let run_id = "20260731-153057-553fcb3";

        assert_eq!(
            parse_session_name(&node_session_name(run_id, "impl-worker", 7)),
            Some(ParsedSession::NodeRun {
                run_id: run_id.into(),
                node_id: "impl-worker".into(),
                iter: 7,
            })
        );
        assert_eq!(
            parse_session_name(&manager_session_name(run_id)),
            Some(ParsedSession::Manager {
                run_id: run_id.into()
            })
        );
        assert_eq!(
            parse_session_name(&shell_session_name(run_id)),
            Some(ParsedSession::Shell {
                run_id: run_id.into()
            })
        );
    }

    #[test]
    fn a_session_name_reads_as_the_session_the_extensions_see() {
        let run_id = "20260731-153057-553fcb3";
        let node = session_ref(&node_session_name(run_id, "worker", 2)).unwrap();
        assert_eq!(node.kind, SessionKind::Node);
        assert_eq!(node.run_id.as_deref(), Some(run_id));
        assert_eq!(node.node_id.as_deref(), Some("worker"));
        assert_eq!(node.iter, Some(2));
        assert_eq!(node.id, node_session_name(run_id, "worker", 2));
        let manager = session_ref(&manager_session_name(run_id)).unwrap();
        assert_eq!(manager.kind, SessionKind::Manager);
        assert_eq!(manager.run_id.as_deref(), Some(run_id));
        assert_eq!(manager.node_id, None);
        let shell = session_ref(&shell_session_name(run_id)).unwrap();
        assert_eq!(shell.kind, SessionKind::Shell);
        assert_eq!(session_ref("pdo-"), None);
    }

    /// CORE-748: a session held outside any Run is no session PDO gives any
    /// more. One left in tmux reads as unrecognised: the orphan sweep kills it.
    #[test]
    fn the_names_of_an_earlier_version_are_known_for_what_they_were_and_parse_no_more() {
        let run = session_run_session_name("20260506-143000-a3f1b2c");
        for name in ["pdo-hosted-1a2b3c4d5e6f", "pdo-support-operator"] {
            assert_eq!(parse_session_name(name), None, "{name}");
            assert_eq!(session_ref(name), None, "{name}");
            assert!(!is_hosted_session(name), "{name}");
        }
        assert!(is_former_hosted_name("pdo-hosted-1a2b3c4d5e6f"));
        for other in [
            "pdo-hosted-",
            "pdo-hosted-1a2b",
            "pdo-hosted-1a2b3c4d5e6g",
            "pdo-support-operator",
            &run,
        ] {
            assert!(!is_former_hosted_name(other), "{other}");
        }
    }

    #[test]
    fn each_actor_has_its_support_agent_by_a_name_of_its_own() {
        let operator = support_session_name_of(&Actor::LocalOperator);
        assert_eq!(operator, "pdo-support-operator");
        assert!(is_support_name(&operator));
        let alice = Actor::Identified {
            namespace: "test".into(),
            id: "alice".into(),
        };
        let bob = Actor::Identified {
            namespace: "test".into(),
            id: "bob".into(),
        };
        let name = support_session_name_of(&alice);
        assert!(name.starts_with(SUPPORT_SESSION_PREFIX), "{name}");
        assert_eq!(name, support_session_name_of(&alice), "stable");
        assert_ne!(name, support_session_name_of(&bob));
        assert!(is_support_name(&name), "{name}");
        for other in ["pdo-support-", "pdo-support-a12", "pdo-support-operator-2"] {
            assert!(!is_support_name(other), "{other}");
        }
    }

    #[test]
    fn shell_session_name_format() {
        assert_eq!(
            shell_session_name("20260506-143000-a3f1b2c"),
            "pdo-shell-20260506-143000-a3f1b2c"
        );
    }

    #[test]
    fn node_session_name_format() {
        assert_eq!(
            node_session_name("20260506-143000-a3f1b2c", "solo", 1),
            "pdo-20260506-143000-a3f1b2c-solo-iter-1"
        );
    }

    #[test]
    fn manager_session_name_format() {
        assert_eq!(
            manager_session_name("20260506-143000-a3f1b2c"),
            "pdo-mgr-20260506-143000-a3f1b2c"
        );
    }
}
