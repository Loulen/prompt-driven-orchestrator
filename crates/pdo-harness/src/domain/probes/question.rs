//! The **native question tool** of a harness (CORE-349, ADR draft « l'outil de
//! question natif déclare et lève l'attente par les hooks du harnais », amends
//! ADR-0069): the dialog a harness renders as a pick-list, answered with the
//! arrows and Enter — no typed byte, so the keystroke rule of ADR-0069 never
//! lifts the wait it opened. The harness's own hooks frame the tool instead: the
//! one before it declares the wait, the one after it lifts it.

use super::removal::REMOVAL_GUARD_TIMEOUT_SECS;
use super::*;

/// A harness's native question tool and the two hooks that frame it, as the
/// harness names them in its settings file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestionTool {
    /// The tool's name, the hooks' matcher (`AskUserQuestion` under `claude`).
    pub tool_name: &'static str,
    /// The hook event that runs before the dialog opens; its input carries the
    /// questions (`PreToolUse`).
    pub before_hook: &'static str,
    /// The hook event that runs once the user answered (`PostToolUse`). A
    /// cancelled dialog emits none, so the wait stays.
    pub after_hook: &'static str,
    /// How its dialog is answered from the keyboard (CORE-366).
    pub dialog: QuestionDialog,
}

/// `claude`'s native question tool (measured on Claude Code 2.1.330):
/// `PreToolUse` receives `tool_input.questions[]` before the dialog opens,
/// `PostToolUse` the answer after an arrow choice, Esc neither.
pub const CLAUDE_QUESTION_TOOL: QuestionTool = QuestionTool {
    tool_name: "AskUserQuestion",
    before_hook: "PreToolUse",
    after_hook: "PostToolUse",
    dialog: QuestionDialog::ClaudeTabs,
};

/// The command the hook before the tool runs: declare the wait, the banner read
/// off the hook's JSON input on stdin. `; exit 0` unconditionally — a refusal or
/// an unreachable daemon must never block the tool.
pub const QUESTION_DECLARE_COMMAND: &str = "pdo wait-user --hook; exit 0";

/// The command the hook after the tool runs: lift the `declared` wait of the
/// token's node, nothing else. `; exit 0` for the same reason.
pub const QUESTION_LIFT_COMMAND: &str = "pdo wait-user --lift; exit 0";

/// The command of the `Stop` hook of a claude node without turn-end
/// auto-completion (CORE-364): its turn end declares the `turn_ended` wait — the
/// daemon keeps it to an interactive node with no wait already shown.
/// `; exit 0` unconditionally: a `Stop` hook only forces the turn to continue on
/// `exit 2`.
pub const TURN_END_WAIT_COMMAND: &str = "pdo wait-user --turn-ended; exit 0";

/// The same with turn-end auto-completion (ADR-0043): `pdo complete --auto`
/// first, then the wait. A completion granted leaves no session to wait in; one
/// refused on an unreleased interactive node already declared its own wait,
/// which the turn end never replaces.
pub const TURN_END_COMPLETE_THEN_WAIT_COMMAND: &str =
    "pdo complete --auto; pdo wait-user --turn-ended; exit 0";

/// The native question tool `harness` declares, or `None` (no hook armed; the
/// agent asks in text and the keystroke lifts the wait, as before). A dispatch
/// point (ADR-0051): read off the catalogue, never off the name — a
/// data-declared harness has none.
pub fn question_tool(harness: &str) -> Option<QuestionTool> {
    probes_for(harness).and_then(|p| p.question_tool())
}

/// The `hooks` entry of a claude-format settings file: `event` runs `command`
/// for tools matching `matcher`.
fn hook_entry(matcher: &str, command: &str) -> serde_json::Value {
    serde_json::json!([{
        "matcher": matcher,
        "hooks": [{ "type": "command", "command": command }],
    }])
}

/// The claude-format settings body that frames `tool` with its two hooks, plus
/// the `Stop` hook of the turn end: it declares the `turn_ended` wait (CORE-364),
/// after `pdo complete --auto` when `autocomplete_turn_end` (ADR-0043); and the
/// hook of the removal `guard`, when the harness has one (CORE-553).
pub fn question_settings_json(
    tool: QuestionTool,
    autocomplete_turn_end: bool,
    guard: Option<RemovalGuard>,
) -> String {
    let mut hooks = serde_json::Map::new();
    let stop = if autocomplete_turn_end {
        TURN_END_COMPLETE_THEN_WAIT_COMMAND
    } else {
        TURN_END_WAIT_COMMAND
    };
    hooks.insert("Stop".into(), hook_entry("", stop));
    hooks.insert(
        tool.before_hook.into(),
        hook_entry(tool.tool_name, QUESTION_DECLARE_COMMAND),
    );
    hooks.insert(
        tool.after_hook.into(),
        hook_entry(tool.tool_name, QUESTION_LIFT_COMMAND),
    );
    if let Some(guard) = guard {
        let mut entry = hook_entry(guard.tool, REMOVAL_GUARD_COMMAND);
        entry[0]["hooks"][0]["timeout"] = REMOVAL_GUARD_TIMEOUT_SECS.into();
        hooks.insert(guard.event.into(), entry);
    }
    serde_json::json!({ "hooks": hooks }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::registry::{CLAUDE, COPILOT, OPENCODE, PI};

    #[test]
    fn only_claude_declares_its_native_question_tool() {
        assert_eq!(question_tool(CLAUDE), Some(CLAUDE_QUESTION_TOOL));
        for harness in [PI, COPILOT, OPENCODE, "my-claude-wrapper"] {
            assert_eq!(question_tool(harness), None, "{harness}");
        }
    }

    #[test]
    fn the_settings_frame_the_tool_with_both_hooks_each_ending_on_exit_zero() {
        let v: serde_json::Value =
            serde_json::from_str(&question_settings_json(CLAUDE_QUESTION_TOOL, false, None))
                .unwrap();
        let before = &v["hooks"]["PreToolUse"][0];
        assert_eq!(before["matcher"], "AskUserQuestion");
        assert_eq!(
            before["hooks"][0]["command"],
            "pdo wait-user --hook; exit 0"
        );
        let after = &v["hooks"]["PostToolUse"][0];
        assert_eq!(after["matcher"], "AskUserQuestion");
        assert_eq!(after["hooks"][0]["command"], "pdo wait-user --lift; exit 0");
        assert_eq!(after["hooks"][0]["type"], "command");
    }

    #[test]
    fn the_turn_end_declares_the_wait_with_and_without_auto_completion() {
        let stop = |autocomplete: bool| {
            let v: serde_json::Value = serde_json::from_str(&question_settings_json(
                CLAUDE_QUESTION_TOOL,
                autocomplete,
                None,
            ))
            .unwrap();
            assert!(v["hooks"]["PreToolUse"].is_array());
            assert!(v["hooks"]["PostToolUse"].is_array());
            assert_eq!(v["hooks"]["Stop"][0]["matcher"], "");
            assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["type"], "command");
            v["hooks"]["Stop"][0]["hooks"][0]["command"].clone()
        };
        assert_eq!(stop(false), "pdo wait-user --turn-ended; exit 0");
        assert_eq!(
            stop(true),
            "pdo complete --auto; pdo wait-user --turn-ended; exit 0"
        );
    }
}
