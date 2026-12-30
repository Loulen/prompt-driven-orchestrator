//! The **blocking dialogs** a harness may show when its session starts
//! (CORE-400) or while it works (CORE-553): a question only a person may
//! answer, which leaves the node silent until someone does. The table is per harness
//! ([`super::HarnessProbes::blocking_dialogs`]); the core recognizes an entry
//! on the node's terminal and declares the wait with its words. It never
//! answers in the person's place.

/// When a harness may show a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogMoment {
    /// Before it takes its prompt, once; an answer may exit the harness.
    Start,
    /// While it works, as often as it asks; no answer ever exits the harness.
    AnyTime,
}

/// One dialog a harness shows, how it is recognized on a terminal, and what
/// the surfaces say about it.
#[derive(Debug, PartialEq, Eq)]
pub struct HarnessDialog {
    /// Stable id, recorded with the wait.
    pub id: &'static str,
    /// The banner's title: who asks.
    pub title: &'static str,
    /// The banner's text: the question, what to answer and where.
    pub text: &'static str,
    /// The banner's tooltip: what follows each answer.
    pub hint: &'static str,
    /// The dialog in one clause, after the node's name on the Run's Info tab.
    pub summary: &'static str,
    /// When it may show. A [`DialogMoment::AnyTime`] one is recognized by its
    /// whole shape ([`super::permission_dialog`]), not by the words below.
    pub moment: DialogMoment,
    /// The question, lowercased: one of them on the screen.
    questions: &'static [&'static str],
    /// The answers it offers, lowercased, as numbered choices: one of them
    /// opening a line of the screen too (past a box border or a cursor). A
    /// question alone is no dialog, nor a line quoting the choices: the
    /// conversation may quote one (a ticket, this very file).
    answers: &'static [&'static str],
}

/// The dialogs `claude` may block on.
pub const CLAUDE_DIALOGS: &[HarnessDialog] = &[
    HarnessDialog {
    id: "managed_settings",
    title: "Claude Code is asking you",
    text: "Trust your organization's managed settings? Answer 1 (yes) or 2 (exit) in the terminal",
    hint: "The node resumes as soon as you answer. 2 exits Claude Code: the node then fails.",
    summary: "Claude Code asks to trust your organization's managed settings",
    moment: DialogMoment::Start,
    questions: &[
        "only accept if you trust your organization",
        "your organization's it administration",
        "managed settings",
    ],
    answers: &["1. yes, i trust these settings", "2. no, exit claude code"],
    },
    // Measured on claude 2.1.333 in a folder it never saw: « Quick safety check », its two
    // choices unnumbered; earlier versions asked « Do you trust the files in this folder? »
    // with numbered ones, the cursor on yes. 2.1.358 asks « Trust this folder? » at a
    // repository's root or outside one.
    HarnessDialog {
        id: "folder_trust",
        title: "Claude Code is asking you",
        text: "Trust this folder? Choose « Yes, I trust this folder » in the terminal: the cursor may start on « No, exit »",
        hint: "The node resumes as soon as you answer. « No, exit » exits Claude Code: the node then fails.",
        summary: "Claude Code asks whether you trust the Run's folder",
        moment: DialogMoment::Start,
        questions: &[
            "quick safety check",
            "do you trust the files in this folder",
            "trust this folder?",
        ],
        answers: &[
            "yes, i trust this folder",
            "1. yes, i trust this folder",
            "1. yes, proceed",
            "no, exit",
            "2. no, exit",
        ],
    },
    // The same question from a worktree or a subfolder of a repository, measured on claude
    // 2.1.358. An entry of its own: its text quotes the line that is on the screen.
    HarnessDialog {
        id: "repository_trust",
        title: "Claude Code is asking you",
        text: "Trust this repository? Choose « Yes, I trust this repository » in the terminal: the cursor starts on « No, exit »",
        hint: "The node resumes as soon as you answer. « No, exit » exits Claude Code: the node then fails.",
        summary: "Claude Code asks whether you trust the Run's repository",
        moment: DialogMoment::Start,
        questions: &["trust this repository?"],
        answers: &["yes, i trust this repository", "no, exit"],
    },
    // A permission asked while the agent works, permissions bypassed: a removal whose target
    // `claude` cannot read, or an `ask` rule of the user's settings (measured on 2.1.358).
    HarnessDialog {
        id: "permission_request",
        title: "Claude Code is asking you",
        text: "Allow a command? Open the terminal, read the command, then answer « Yes » or « No »",
        hint: "The node resumes as soon as you answer. If the agent stops after « No », tell it in the terminal what to do instead.",
        summary: "Claude Code asks whether to run a command",
        moment: DialogMoment::AnyTime,
        questions: &[],
        answers: &[],
    },
];

/// How many lines, from the bottom of a capture, a dialog is looked for: a
/// harness draws it at the bottom of its screen, while a capture may carry
/// scrollback where an answered dialog lingers.
const DIALOG_LINES: usize = 20;

/// The dialog of `dialogs` that `capture` shows, if any. `capture` is a raw
/// terminal capture (ANSI escapes kept, blank padding below). A dialog of any
/// time comes first: recognized by its shape, it is on the screen for sure,
/// where the words of another may be quoted.
pub fn shown_dialog(
    dialogs: &'static [HarnessDialog],
    capture: &str,
) -> Option<&'static HarnessDialog> {
    if dialogs.is_empty() {
        return None;
    }
    let lines = bottom(capture, DIALOG_LINES);
    let screen = lines.join(" ");
    let of = |moment| dialogs.iter().filter(move |d| d.moment == moment);
    of(DialogMoment::AnyTime)
        .find(|_| super::permission_dialog::on_screen(&lines))
        .or_else(|| {
            of(DialogMoment::Start).find(|d| {
                d.questions.iter().any(|q| screen.contains(q))
                    && lines
                        .iter()
                        .any(|line| d.answers.iter().any(|a| choice(line).starts_with(a)))
            })
        })
}

/// The last `n` non-blank lines of `capture`, normalized.
fn bottom(capture: &str, n: usize) -> Vec<String> {
    let lines: Vec<String> = capture
        .lines()
        .map(normalized)
        .filter(|l| !l.is_empty())
        .collect();
    lines[lines.len().saturating_sub(n)..].to_vec()
}

/// A normalized line without what may draw before a choice: a box border, a
/// selection cursor, spaces.
pub(super) fn choice(line: &str) -> &str {
    line.trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, '│' | '|' | '❯' | '>' | '›' | '*' | '●')
    })
}

/// Escapes stripped, lowercased, typographic apostrophes straightened,
/// whitespace collapsed: neither escapes nor padding split a marker.
fn normalized(text: &str) -> String {
    strip_escapes(text)
        .to_lowercase()
        .replace(['\u{2019}', '\u{2018}'], "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text` without its CSI escape sequences (`ESC [ … final`), its OSC ones
/// (`ESC ] … ESC \` or `BEL`, a hyperlink), nor the character after a lone escape.
fn strip_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('[') => {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\u{7}' {
                        break;
                    }
                    if c == '\u{1b}' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The blocking dialog of `harness` this terminal `pane` shows, dispatched to
/// its table (CORE-400). A harness with no table answers `None`.
pub fn blocking_dialog(harness: &str, pane: &str) -> Option<&'static HarnessDialog> {
    shown_dialog(super::resolved(harness).blocking_dialogs(), pane)
}

/// When `harness` shows its dialog `id`, as recorded with a wait; one its table
/// does not know (a log of another version) reads as a dialog of its start.
pub fn dialog_moment(harness: &str, id: &str) -> DialogMoment {
    super::resolved(harness)
        .blocking_dialogs()
        .iter()
        .find(|d| d.id == id)
        .map_or(DialogMoment::Start, |d| d.moment)
}

/// Whether `harness` has any blocking dialog to watch for: without one, its
/// terminal is never captured for it.
pub fn has_blocking_dialogs(harness: &str) -> bool {
    !super::resolved(harness).blocking_dialogs().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dialog as `claude` draws it, in a box, a choice highlighted.
    const MANAGED_SETTINGS: &str = "\
╭──────────────────────────────────────────────────────────────╮
│ Managed settings                                              │
│                                                               │
│ Your organization has configured settings for Claude Code.    │
│ Only accept if you trust your organization\u{2019}s IT administration. │
│                                                               │
│ \u{1b}[36m❯ 1. Yes, I trust these settings\u{1b}[0m                       │
│   2. No, exit Claude Code                                     │
╰──────────────────────────────────────────────────────────────╯


";

    #[test]
    fn the_managed_settings_dialog_is_recognized_on_its_screen() {
        let shown = shown_dialog(CLAUDE_DIALOGS, MANAGED_SETTINGS).expect("recognized");
        assert_eq!(shown.id, "managed_settings");
        assert_eq!(shown.title, "Claude Code is asking you");
        assert!(shown
            .text
            .contains("Answer 1 (yes) or 2 (exit) in the terminal"));
    }

    #[test]
    fn the_dialog_printed_plainly_is_recognized_too() {
        let plain = "Only accept if you trust your organization's IT administration.\n\
                     1. Yes, I trust these settings\n2. No, exit Claude Code\n";
        assert!(shown_dialog(CLAUDE_DIALOGS, plain).is_some());
    }

    /// The screens of the trust dialog, captured from `claude` (escapes kept).
    const QUICK_SAFETY_CHECK: &str =
        include_str!("../../../tests/fixtures/dialogs/claude-2.1.333-quick-safety-check.txt");
    const TRUST_FOLDER: &str =
        include_str!("../../../tests/fixtures/dialogs/claude-2.1.358-trust-folder.txt");
    const TRUST_REPOSITORY: &str =
        include_str!("../../../tests/fixtures/dialogs/claude-2.1.358-trust-repository.txt");
    const TRUST_REPOSITORY_NARROW: &str = include_str!(
        "../../../tests/fixtures/dialogs/claude-2.1.358-trust-repository-25-columns.txt"
    );

    #[test]
    fn the_repository_trust_dialog_names_the_line_to_choose_and_where_the_cursor_starts() {
        for screen in [TRUST_REPOSITORY, TRUST_REPOSITORY_NARROW] {
            let shown = shown_dialog(CLAUDE_DIALOGS, screen).expect("recognized");
            assert_eq!(shown.id, "repository_trust");
            assert_eq!(shown.title, "Claude Code is asking you");
            assert_eq!(
                shown.text,
                "Trust this repository? Choose « Yes, I trust this repository » in the terminal: \
                 the cursor starts on « No, exit »"
            );
            assert_eq!(
                shown.summary,
                "Claude Code asks whether you trust the Run's repository"
            );
        }
    }

    #[test]
    fn the_folder_trust_dialog_is_recognized_in_each_of_its_wordings() {
        let numbered = "Do you trust the files in this folder?\n/tmp/run-target\n\
                        ❯ 1. Yes, proceed\n  2. No, exit\n";
        for screen in [TRUST_FOLDER, QUICK_SAFETY_CHECK, numbered] {
            let shown = shown_dialog(CLAUDE_DIALOGS, screen).expect("recognized");
            assert_eq!(shown.id, "folder_trust");
            assert_eq!(shown.title, "Claude Code is asking you");
            assert_eq!(
                shown.text,
                "Trust this folder? Choose « Yes, I trust this folder » in the terminal: the \
                 cursor may start on « No, exit »"
            );
            assert_eq!(
                shown.summary,
                "Claude Code asks whether you trust the Run's folder"
            );
        }
    }

    #[test]
    fn the_trust_questions_quoted_by_an_agent_are_no_dialog() {
        for subject in ["repository", "folder"] {
            let alone = format!("● Claude Code asks « Trust this {subject}? » at start.\n\n> \n");
            assert!(shown_dialog(CLAUDE_DIALOGS, &alone).is_none(), "{alone}");
            let with_answers = format!(
                "● It asked « Trust this {subject}? », then « No, exit » / « Yes, I trust this \
                 {subject} ».\n\n> \n"
            );
            assert!(
                shown_dialog(CLAUDE_DIALOGS, &with_answers).is_none(),
                "{with_answers}"
            );
        }
    }

    #[test]
    fn the_folder_trust_question_quoted_in_a_conversation_is_no_dialog() {
        let quoted = "> it stopped on « Quick safety check: Is this a project you created » \
                      then « Yes, I trust this folder »\n  ? for shortcuts";
        assert!(shown_dialog(CLAUDE_DIALOGS, quoted).is_none());
    }

    #[test]
    fn a_screen_without_the_dialog_shows_none() {
        let working = "● Reading src/main.rs\n  ⎿ 120 lines\n\n> \n  ? for shortcuts\n";
        assert!(shown_dialog(CLAUDE_DIALOGS, working).is_none());
        assert!(shown_dialog(CLAUDE_DIALOGS, "").is_none());
    }

    #[test]
    fn a_quoted_question_without_its_answers_is_no_dialog() {
        let quoted = "> the banner says « Only accept if you trust your organization's IT \
                      administration »\n  ? for shortcuts";
        assert!(shown_dialog(CLAUDE_DIALOGS, quoted).is_none());
    }

    #[test]
    fn the_dialog_quoted_on_one_line_is_no_dialog() {
        // The ticket text as a tracker prints it, or source code.
        let ticket = "Premier dialogue reconnu : « Only accept if you trust your organization's IT \
                      administration… 1. Yes, I trust these settings / 2. No, exit Claude Code ».\n";
        assert!(shown_dialog(CLAUDE_DIALOGS, ticket).is_none());
        let code =
            "    questions: &[\"managed settings\"],\n    answers: &[\"1. yes, i trust these \
                    settings\"],\n";
        assert!(shown_dialog(CLAUDE_DIALOGS, code).is_none());
    }

    #[test]
    fn an_answered_dialog_scrolled_above_the_screen_is_no_longer_shown() {
        let mut capture = MANAGED_SETTINGS.to_string();
        for i in 0..DIALOG_LINES {
            capture.push_str(&format!("● step {i}\n"));
        }
        assert!(shown_dialog(CLAUDE_DIALOGS, &capture).is_none());
    }

    #[test]
    fn a_harness_without_dialogs_never_recognizes_one() {
        use crate::domain::probes::{blocking_dialog, has_blocking_dialogs};
        use crate::domain::registry::{CLAUDE, PI};
        assert!(shown_dialog(&[], MANAGED_SETTINGS).is_none());
        assert!(blocking_dialog(CLAUDE, MANAGED_SETTINGS).is_some());
        assert!(has_blocking_dialogs(CLAUDE));
        assert!(blocking_dialog(PI, MANAGED_SETTINGS).is_none());
        assert!(!has_blocking_dialogs("opencode"));
    }
}
