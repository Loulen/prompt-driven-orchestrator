//! The **Profil de saisie** of a harness (CONTEXT.md, ADR draft « la Réponse est
//! tapée dans la saisie de l'agent »): what PDO knows of the harness's input
//! box to write into it as a person would — the key that breaks a line without
//! submitting, the keys that empty it, and how to read on screen what it holds.
//!
//! Pure: a text in, keystrokes out; a screen in, the input it shows out. The
//! keys are tmux key names, among [`crate::probes::Keystroke::named`]'s: a key
//! crosses a process boundary by its name (a node on a Runner) and only a key
//! of that list may be pressed there.

use serde::{Deserialize, Serialize};

use crate::domain::probes::Keystroke;

/// The longest run of characters typed in one go. Measured on Claude Code
/// 2.1.333: 800 characters in one burst arrive as « [Pasted text #1] », a
/// paste; chunks of 100 characters [`TYPING_PACE_MS`] apart are typing.
pub const TYPING_CHUNK_CHARS: usize = 100;

/// The pause between two keystrokes when PDO types (milliseconds).
pub const TYPING_PACE_MS: u64 = 20;

/// What a harness declares of its input box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputProfile {
    /// The key that breaks a line without submitting (`C-j`).
    pub newline: String,
    /// The key that moves the cursor one line down; pressed once per line the
    /// input holds, it reaches the input's last line.
    #[serde(default = "down")]
    pub down: String,
    /// The key that moves the cursor to the end of its line.
    #[serde(default = "end")]
    pub end: String,
    /// The keys that erase the line the cursor ends and join it to the one
    /// above; pressed once per line the input holds, they empty it. Never
    /// `Escape`: on a harness at work it interrupts the agent's turn.
    pub erase_line: Vec<String>,
    /// What opens the input's first line on screen (`❯`), empty when nothing
    /// does.
    #[serde(default)]
    pub prompt: String,
    /// The width of the indent of the input's next lines on screen.
    #[serde(default)]
    pub indent: usize,
}

fn down() -> String {
    "Down".to_string()
}

fn end() -> String {
    "End".to_string()
}

/// What an input box shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputOnScreen {
    /// The text, its line breaks as `\n`, a line the screen wrapped joined
    /// back.
    pub text: String,
    /// How many screen lines the box holds (at least one).
    pub lines: usize,
}

impl InputProfile {
    /// The key names this profile presses that no session may receive: a
    /// profile naming one is refused whole.
    pub fn unknown_keys(&self) -> Vec<String> {
        std::iter::once(&self.newline)
            .chain([&self.down, &self.end])
            .chain(self.erase_line.iter())
            .filter(|k| Keystroke::named(k).is_none())
            .cloned()
            .collect()
    }

    /// The keystrokes that type `text`: each line typed literally in chunks
    /// of at most [`TYPING_CHUNK_CHARS`], the line breaks with the newline
    /// key; no Enter. A tab is typed as four spaces: a harness reads the Tab
    /// key as a command of its own (completion, mode).
    pub fn type_keys(&self, text: &str) -> Vec<Keystroke> {
        let text = text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\t', "    ");
        let mut keys = Vec::new();
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                keys.extend(Keystroke::named(&self.newline));
            }
            let chars: Vec<char> = line.chars().collect();
            for chunk in chars.chunks(TYPING_CHUNK_CHARS) {
                keys.push(Keystroke::Text(chunk.iter().collect()));
            }
        }
        keys
    }

    /// The keystrokes that empty an input of `lines` screen lines: the cursor
    /// to its last line and its end, then one line erased per line, plus one
    /// for good measure.
    pub fn clear_keys(&self, lines: usize) -> Vec<Keystroke> {
        let mut keys = Vec::new();
        for _ in 0..lines {
            keys.extend(Keystroke::named(&self.down));
        }
        keys.extend(Keystroke::named(&self.end));
        for _ in 0..=lines {
            keys.extend(self.erase_line.iter().filter_map(|k| Keystroke::named(k)));
        }
        keys
    }

    /// The input `screen` shows (escapes allowed): the lines between the last
    /// two rules of the screen, the prompt and the indent taken off. `None`
    /// when the screen shows no input box (a dialog, the harness starting).
    pub fn read(&self, screen: &str) -> Option<InputOnScreen> {
        let plain = strip_escapes(screen);
        let lines: Vec<&str> = plain.lines().map(|l| l.trim_end()).collect();
        let mut rules = lines
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, l)| is_rule(l))
            .map(|(i, _)| i);
        let bottom = rules.next()?;
        let top = rules.next()?;
        let width = lines[bottom].trim().chars().count();
        let body = &lines[top + 1..bottom];
        if body.is_empty() {
            return Some(InputOnScreen {
                text: String::new(),
                lines: 1,
            });
        }
        let mut text = String::new();
        let mut previous_width = 0usize;
        for (i, raw) in body.iter().enumerate() {
            let content = if i == 0 {
                self.after_prompt(raw)
            } else {
                after_indent(raw, self.indent)
            };
            if i > 0 {
                let first_word = content.split(' ').next().unwrap_or("").chars().count();
                if previous_width >= width {
                    // Broken in the middle of a word at the screen's edge.
                } else if previous_width + 1 + first_word > width && !content.is_empty() {
                    // Wrapped at a word: the space the wrap took.
                    text.push(' ');
                } else {
                    text.push('\n');
                }
            }
            text.push_str(content);
            previous_width = raw.chars().count();
        }
        Some(InputOnScreen {
            text: text.trim_end().to_string(),
            lines: body.len(),
        })
    }

    /// `line` without the prompt and the one space (or no-break space) after.
    fn after_prompt<'a>(&self, line: &'a str) -> &'a str {
        let line = line.trim_start_matches(' ');
        let rest = line.strip_prefix(self.prompt.as_str()).unwrap_or(line);
        rest.strip_prefix([' ', '\u{a0}']).unwrap_or(rest)
    }
}

/// `line` without at most `indent` leading spaces.
fn after_indent(line: &str, indent: usize) -> &str {
    let spaces = line.chars().take(indent).take_while(|c| *c == ' ').count();
    &line[spaces..]
}

/// A horizontal rule: a line of box-drawing dashes only.
fn is_rule(line: &str) -> bool {
    let line = line.trim();
    line.chars().count() >= 10 && line.chars().all(|c| c == '─')
}

/// `text` without its CSI escape sequences, nor the character after a lone
/// escape.
fn strip_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        if chars.next() == Some('[') {
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        }
    }
    out
}

/// The profile of the harnesses whose input box is a `❯` line between two
/// rules, its next lines indented by two: Claude Code (measured on 2.1.333)
/// and Copilot CLI (measured on 1.0.105). `C-j` breaks a line on both
/// (`S-Enter` and `M-Enter` too); `C-u` erases a line's text, `BSpace` joins
/// it to the one above.
pub fn prompt_box() -> InputProfile {
    InputProfile {
        newline: "C-j".to_string(),
        down: down(),
        end: end(),
        erase_line: vec!["C-u".to_string(), "BSpace".to_string()],
        prompt: "❯".to_string(),
        indent: 2,
    }
}

/// pi's input box (measured on 1.5.2): lines between two rules, no prompt, no
/// indent. `C-j` and `S-Enter` break a line (`M-Enter` submits a follow-up);
/// `C-u` and `BSpace` erase as on Claude Code.
pub fn bare_box() -> InputProfile {
    InputProfile {
        prompt: String::new(),
        indent: 0,
        ..prompt_box()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> Keystroke {
        Keystroke::Text(t.to_string())
    }

    fn key(k: &'static str) -> Keystroke {
        Keystroke::Key(k)
    }

    #[test]
    fn a_multi_line_text_is_typed_line_by_line_with_the_newline_key_and_no_enter() {
        let keys = prompt_box().type_keys("Keep <b>30</b> days.\r\nAnd log it.\n");
        assert_eq!(
            keys,
            vec![
                text("Keep <b>30</b> days."),
                key("C-j"),
                text("And log it."),
                key("C-j"),
            ]
        );
        assert!(!keys.contains(&key("Enter")));
    }

    #[test]
    fn a_long_line_is_typed_in_chunks_a_harness_does_not_take_for_a_paste() {
        let line = "é".repeat(250);
        let keys = prompt_box().type_keys(&line);
        assert_eq!(keys.len(), 3);
        assert_eq!(keys[0], text(&"é".repeat(100)));
        assert_eq!(keys[2], text(&"é".repeat(50)));
    }

    #[test]
    fn a_tab_is_typed_as_spaces() {
        assert_eq!(prompt_box().type_keys("a\tb"), vec![text("a    b")]);
    }

    #[test]
    fn clearing_goes_to_the_last_line_and_erases_each_line() {
        let keys = prompt_box().clear_keys(2);
        assert_eq!(
            keys,
            vec![
                key("Down"),
                key("Down"),
                key("End"),
                key("C-u"),
                key("BSpace"),
                key("C-u"),
                key("BSpace"),
                key("C-u"),
                key("BSpace"),
            ]
        );
    }

    #[test]
    fn the_builtin_profiles_press_only_keys_a_session_may_receive() {
        assert!(prompt_box().unknown_keys().is_empty());
        assert!(bare_box().unknown_keys().is_empty());
        let mut odd = prompt_box();
        odd.erase_line = vec!["Escape".to_string()];
        assert_eq!(odd.unknown_keys(), vec!["Escape".to_string()]);
    }

    const RULE: &str = "────────────────────────────────────────";

    /// A Claude Code screen 40 columns wide, its input holding `body`.
    fn claude_screen(body: &[&str]) -> String {
        let mut lines = vec![
            "● Done.".to_string(),
            String::new(),
            format!("\u{1b}[38;5;244m{RULE}\u{1b}[39m"),
        ];
        lines.extend(body.iter().map(|l| l.to_string()));
        lines.push(RULE.to_string());
        lines.push("  ⏵⏵ bypass permissions on (shift+tab to cycle)".to_string());
        lines.join("\n")
    }

    #[test]
    fn reads_claude_codes_input_line_breaks_included() {
        let screen = claude_screen(&["❯\u{a0}Keep <b>30</b> days.", "  And log it."]);
        assert_eq!(
            prompt_box().read(&screen),
            Some(InputOnScreen {
                text: "Keep <b>30</b> days.\nAnd log it.".to_string(),
                lines: 2,
            })
        );
    }

    #[test]
    fn reads_an_empty_input() {
        let screen = claude_screen(&["❯\u{a0}\u{1b}[7m \u{1b}[0m"]);
        assert_eq!(prompt_box().read(&screen).unwrap().text, "");
    }

    #[test]
    fn a_line_the_screen_wrapped_is_joined_back() {
        // 40 columns: « ❯ » + 4 words of 9 = 2 + 39 = 41 > 40, so the screen
        // wrapped before the fourth word.
        let screen = claude_screen(&[
            "❯ abcdefghi abcdefghi abcdefghi",
            "  abcdefghi end",
            "  short",
        ]);
        assert_eq!(
            prompt_box().read(&screen).unwrap().text,
            "abcdefghi abcdefghi abcdefghi abcdefghi end\nshort"
        );
    }

    #[test]
    fn reads_pis_bare_box() {
        let screen = format!(
            "Error: something\n{RULE}\nfirst line\n  indented <b>\n{RULE}\n/tmp/x (master)\n1.0%/128k"
        );
        assert_eq!(
            bare_box().read(&screen).unwrap().text,
            "first line\n  indented <b>"
        );
    }

    #[test]
    fn a_screen_without_an_input_box_reads_nothing() {
        assert_eq!(prompt_box().read("Do you trust this folder?\n❯ 1. Yes"), None);
    }
}
