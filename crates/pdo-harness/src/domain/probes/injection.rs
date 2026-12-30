//! What PDO writes into a harness's `{settings}` hole, and the notes it says
//! once when a capability is absent.

use super::*;

/// The settings injected via `claude --settings` to arm a turn-end `Stop` hook
/// (#433, ADR-0043). On every turn end the hook runs `pdo complete --auto` and
/// then `exit 0` **unconditionally**: a `Stop` hook only forces the turn to
/// continue on `exit 2` / `{"decision":"block"}`, so the `; exit 0` swallows the
/// recoverable `exit 3` of a still-missing output (ADR-0035 — nothing recorded)
/// and the hook can never loop or complete prematurely. `--settings` MERGES
/// additively over `~/.claude` (confirmed against the pinned CLI: "load
/// additional settings"), so this clobbers no user hook. `pdo` is on the session
/// PATH (host and container) and the hook inherits the `PDO_*`/`PDO_DAEMON_URL`
/// exports the session wrapper sets, so no env has to be threaded into the JSON.
pub const STOP_HOOK_SETTINGS_JSON: &str = r#"{"hooks":{"Stop":[{"matcher":"","hooks":[{"type":"command","command":"pdo complete --auto; exit 0"}]}]}}"#;

/// Whether `harness`'s `{settings}` hole takes PDO's **claude-format settings
/// file** (#705) — for the turn-end hook, the claude half of
/// [`turn_end_injection`].
///
/// The hole means "an injected settings file" (ADR-0043), but the *format* of what
/// PDO writes is claude's. `pi` has the hole too and fills it with `-e <extension>`
/// (CONTEXT.md § "Extension de fin de tour"): handed the claude JSON, pi would load
/// it as an extension and refuse to start. So the writers ask here before writing:
///
/// - a **first-party** harness takes the file only if its end-of-turn substrate is
///   claude's transcript (the `Stop` hook is that substrate) — `claude` yes, `pi`
///   no (its substrate is its own extension, [`TurnEndSubstrate::PiAgentSettled`]);
/// - a **data-declared** harness (no probes) keeps the pre-#705 behaviour: a hole
///   means the file — a user wrapping `claude` in their own descriptor still gets
///   the hook.
///
/// A dispatch point, not a presence guard (ADR-0051): the answer is read off the
/// harness's declared substrate, never off its name.
pub fn settings_hole_takes_claude_file(harness: &str) -> bool {
    match probes_for(harness) {
        None => true,
        Some(p) => matches!(
            p.turn_end_substrate(),
            Some(TurnEndSubstrate::ClaudeTranscript)
        ),
    }
}

/// The per-node **turn-end file** a harness's `{settings}` hole takes when
/// `autocomplete_turn_end` is on (ADR-0043 and its application to `pi`, #707): what
/// to name it (a suffix after `<node>-iter-<n>`) and what to write in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnEndInjection {
    /// File-name suffix beside the prompt: `.settings.json` (claude), `.turn-end.ts`
    /// (pi). Distinct suffixes, so a resumed node on either harness rewrites its own
    /// file idempotently and never another harness's.
    pub suffix: &'static str,
    /// The file body, byte for byte.
    pub body: &'static str,
}

/// `claude`'s injection: the `Stop`-hook settings JSON of #433, through `--settings`.
const CLAUDE_TURN_END_INJECTION: TurnEndInjection = TurnEndInjection {
    suffix: ".settings.json",
    body: STOP_HOOK_SETTINGS_JSON,
};

/// `pi`'s injection: the `agent_settled` extension, through `-e`.
const PI_TURN_END_INJECTION: TurnEndInjection = TurnEndInjection {
    suffix: crate::domain::pi_session::TURN_END_EXTENSION_SUFFIX,
    body: crate::domain::pi_session::TURN_END_EXTENSION_TS,
};

/// `pi`'s injection on an interactive node without auto-completion (CORE-497):
/// the extension that only declares the `turn_ended` wait.
const PI_TURN_END_WAIT_INJECTION: TurnEndInjection = TurnEndInjection {
    suffix: crate::domain::pi_session::TURN_END_EXTENSION_SUFFIX,
    body: crate::domain::pi_session::TURN_END_WAIT_EXTENSION_TS,
};

/// What a node's turn end must do, as the launch knows it: complete the node
/// (`autocomplete_turn_end`, ADR-0043) and/or declare its `turn_ended` wait
/// (an interactive node, ADR-0113).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TurnEndArming {
    /// Turn-end auto-completion is on (the instance setting, never for a script).
    pub autocomplete: bool,
    /// The node is interactive: its turn end declares the `turn_ended` wait.
    pub interactive: bool,
}

/// What PDO writes into `harness`'s `{settings}` hole to arm turn-end
/// auto-completion, or `None` when nothing must be written (the token then drops at
/// render, so `-e`/`--settings` never reach the argv empty).
///
/// A dispatch point (ADR-0051): read off the declared end-of-turn substrate, never
/// off the name —
/// - [`TurnEndSubstrate::ClaudeTranscript`] ⇒ the claude `Stop`-hook JSON;
/// - [`TurnEndSubstrate::PiAgentSettled`] ⇒ the pi extension;
/// - [`TurnEndSubstrate::CopilotEventJournal`] ⇒ `None` (the journal needs no
///   injection, and `copilot` has no hole anyway);
/// - a **data-declared** harness (no probes) ⇒ the claude file, the pre-#705
///   behaviour: a user wrapping `claude` in their own descriptor keeps the hook.
///
/// One switch governs every harness: the caller checks `autocomplete_turn_end` once,
/// then asks here what the harness takes — no `pi`-specific setting.
pub fn turn_end_injection(harness: &str) -> Option<TurnEndInjection> {
    match probes_for(harness) {
        None => Some(CLAUDE_TURN_END_INJECTION),
        Some(p) => match p.turn_end_substrate() {
            Some(TurnEndSubstrate::ClaudeTranscript) => Some(CLAUDE_TURN_END_INJECTION),
            Some(TurnEndSubstrate::PiAgentSettled) => Some(PI_TURN_END_INJECTION),
            Some(TurnEndSubstrate::CopilotEventJournal) | None => None,
        },
    }
}

/// What an interactive node's `{settings}` hole takes to declare its turn end's
/// wait without auto-completion: pi's wait-only extension. `None` elsewhere — a
/// `claude` node carries its `Stop` hook in the question file, a data-declared
/// harness has no turn-end wait. A dispatch point (ADR-0051), read off the
/// substrate.
fn turn_end_wait_injection(harness: &str) -> Option<TurnEndInjection> {
    probes_for(harness)
        .and_then(|p| p.turn_end_substrate())
        .filter(|s| *s == TurnEndSubstrate::PiAgentSettled)
        .map(|_| PI_TURN_END_WAIT_INJECTION)
}

/// The per-node file a harness's `{settings}` hole takes at launch: what to name
/// it (a suffix after `<node>-iter-<n>`) and what to write in it. Owned, because
/// the claude file is composed of the hooks the harness and the setting arm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSettings {
    pub suffix: &'static str,
    pub body: String,
}

/// What PDO writes into an agent node's `{settings}` hole at launch, or `None`
/// (the token then drops at render). Two independent sources, one file:
///
/// - the turn end: auto-completion when `autocomplete_turn_end` is on
///   ([`turn_end_injection`], ADR-0043), and the `turn_ended` wait of an
///   interactive node (ADR-0113) — under `pi`, the extension is written for an
///   interactive node even without auto-completion, and then only declares the
///   wait (CORE-497);
/// - the **native question tool** the harness declares ([`question_tool`],
///   CORE-349), armed on every node of the harness whatever the setting, and
///   only into a hole that takes the claude-format file
///   ([`settings_hole_takes_claude_file`]): its hooks are claude settings. The
///   hook of its removal guard ([`removal_guard`], CORE-553) goes with them.
///
/// The claude file of a harness with the question tool (`claude`) always
/// carries a `Stop` hook beside the question hooks: its turn end declares the
/// `turn_ended` wait of an interactive node (CORE-364), after
/// `pdo complete --auto` when the setting is on. A data-declared harness keeps
/// the bare auto-completion hook: no turn-end wait.
pub fn session_settings(harness: &str, arming: TurnEndArming) -> Option<SessionSettings> {
    let turn_end = if arming.autocomplete {
        turn_end_injection(harness)
    } else if arming.interactive {
        turn_end_wait_injection(harness)
    } else {
        None
    };
    let question = question_tool(harness).filter(|_| settings_hole_takes_claude_file(harness));
    match (turn_end, question) {
        (None, None) => None,
        (Some(t), None) => Some(SessionSettings {
            suffix: t.suffix,
            body: t.body.to_string(),
        }),
        // The question hooks are claude settings, so only a claude-file hole gets
        // here, and its turn-end injection, when on, is claude's `Stop` hook.
        // The `Stop` hook is there either way: it declares the turn end's wait.
        (t, Some(tool)) => Some(SessionSettings {
            suffix: CLAUDE_TURN_END_INJECTION.suffix,
            body: question_settings_json(
                tool,
                t == Some(CLAUDE_TURN_END_INJECTION),
                removal_guard(harness),
            ),
        }),
    }
}

/// The one-time note for a node whose harness has **no turn-end substrate** while
/// turn-end auto-completion is enabled (ADR-0051 / correctif AC #7). `Some(msg)`
/// when the setting cannot be honoured for `harness`, `None` for a harness that
/// has the substrate (`claude`). Pure and testable, the twin of
/// [`staging_set_absence_note`]: the setting stops being a silent no-op.
pub fn turn_end_absence_note(harness: &str) -> Option<String> {
    if capabilities(harness).turn_end {
        return None;
    }
    Some(format!(
        "turn-end auto-completion is enabled but harness `{harness}` has no end-of-turn substrate \
         (#613, ADR-0051) — this node will not be auto-completed on turn end; complete it by \
         signalling `pdo complete` or leave it attached"
    ))
}

/// The one-time note for a sandboxed Run whose node runs on a harness with no
/// staging set (ADR-0063). `Some(msg)` when `harness` lacks a set, `None` when it
/// declares one (`claude`). Pure and testable, modelled on
/// `price_table::diagnostic`.
pub fn staging_set_absence_note(harness: &str) -> Option<String> {
    if capabilities(harness).staging {
        return None;
    }
    Some(format!(
        "sandbox: harness `{harness}` has no staging set (#553, ADR-0063) — this Run's session \
         holds only by the profile's image and its `$HOME` exceptions, without a staged home \
         (credentials, settings) or autonomy fixups (pre-granted trust, permissions bypass)"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::registry::{CLAUDE, COPILOT, OPENCODE, PI};

    fn hooks(settings: &SessionSettings) -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(&settings.body).unwrap()["hooks"].clone()
    }

    #[test]
    fn a_claude_node_carries_the_question_hooks_with_and_without_turn_end() {
        let off = session_settings(CLAUDE, OFF).expect("claude always gets its file");
        assert_eq!(off.suffix, ".settings.json");
        assert_eq!(
            hooks(&off)["Stop"][0]["hooks"][0]["command"],
            TURN_END_WAIT_COMMAND,
            "the turn end declares the wait even without auto-completion"
        );
        assert!(hooks(&off)["PreToolUse"].is_array());
        assert!(hooks(&off)["PostToolUse"].is_array());

        let on = session_settings(CLAUDE, AUTOCOMPLETE).unwrap();
        assert_eq!(on.suffix, ".settings.json");
        assert_eq!(
            hooks(&on)["Stop"][0]["hooks"][0]["command"],
            TURN_END_COMPLETE_THEN_WAIT_COMMAND
        );
        assert!(hooks(&on)["PreToolUse"].is_array());
        assert!(hooks(&on)["PostToolUse"].is_array());
    }

    #[test]
    fn a_claude_node_carries_the_removal_guard_beside_its_other_hooks() {
        for arming in ALL_ARMINGS {
            let settings = session_settings(CLAUDE, arming).unwrap();
            assert_eq!(
                hooks(&settings)["PermissionRequest"],
                serde_json::json!([{
                    "matcher": "Bash",
                    "hooks": [{
                        "type": "command",
                        "command": "pdo hook permission-request; exit 0",
                        "timeout": 5,
                    }],
                }])
            );
            // The other hooks are what they are without it.
            let mut others = hooks(&settings);
            others.as_object_mut().unwrap().remove("PermissionRequest");
            let without = question_settings_json(CLAUDE_QUESTION_TOOL, arming.autocomplete, None);
            assert_eq!(serde_json::json!({ "hooks": others }).to_string(), without);
        }
        // No other harness's file carries it.
        for harness in [PI, COPILOT, OPENCODE, "my-claude-wrapper"] {
            for arming in ALL_ARMINGS {
                let body = session_settings(harness, arming).map(|s| s.body);
                assert!(
                    !body.unwrap_or_default().contains("PermissionRequest"),
                    "{harness}"
                );
            }
        }
    }

    #[test]
    fn a_harness_without_the_question_tool_gets_no_question_hook() {
        for arming in ALL_ARMINGS {
            assert_eq!(session_settings(COPILOT, arming), None);
            assert_eq!(session_settings(OPENCODE, arming.off_autocomplete()), None);
        }
        // A data-declared harness keeps the bare Stop hook, byte for byte, and only
        // with auto-completion: no turn-end wait.
        let wrapper = session_settings("my-claude-wrapper", AUTOCOMPLETE).unwrap();
        assert_eq!(wrapper.body, STOP_HOOK_SETTINGS_JSON);
        assert_eq!(session_settings("my-claude-wrapper", INTERACTIVE), None);
        assert_eq!(session_settings("my-claude-wrapper", OFF), None);
    }

    #[test]
    fn a_pi_node_gets_its_extension_when_interactive_or_auto_completed() {
        // CORE-497: interactive × auto-completion.
        let body = |arming| session_settings(PI, arming).map(|s| (s.suffix, s.body));
        let ext = |b: &str| Some((".turn-end.ts", b.to_string()));
        assert_eq!(body(OFF), None, "non-interactive, no auto-completion");
        assert_eq!(
            body(AUTOCOMPLETE),
            ext(crate::domain::pi_session::TURN_END_EXTENSION_TS)
        );
        assert_eq!(
            body(BOTH),
            ext(crate::domain::pi_session::TURN_END_EXTENSION_TS)
        );
        assert_eq!(
            body(INTERACTIVE),
            ext(crate::domain::pi_session::TURN_END_WAIT_EXTENSION_TS)
        );
    }

    #[test]
    fn a_claude_node_gets_its_file_whatever_the_interactivity() {
        assert_eq!(
            session_settings(CLAUDE, OFF),
            session_settings(CLAUDE, INTERACTIVE)
        );
        assert_eq!(
            session_settings(CLAUDE, AUTOCOMPLETE),
            session_settings(CLAUDE, BOTH)
        );
    }

    const OFF: TurnEndArming = TurnEndArming {
        autocomplete: false,
        interactive: false,
    };
    const AUTOCOMPLETE: TurnEndArming = TurnEndArming {
        autocomplete: true,
        interactive: false,
    };
    const INTERACTIVE: TurnEndArming = TurnEndArming {
        autocomplete: false,
        interactive: true,
    };
    const BOTH: TurnEndArming = TurnEndArming {
        autocomplete: true,
        interactive: true,
    };
    const ALL_ARMINGS: [TurnEndArming; 4] = [OFF, AUTOCOMPLETE, INTERACTIVE, BOTH];

    impl TurnEndArming {
        fn off_autocomplete(self) -> Self {
            Self {
                autocomplete: false,
                ..self
            }
        }
    }
}
