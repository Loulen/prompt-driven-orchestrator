//! How `claude`'s question « Do you want to proceed? » is read on a terminal
//! (CORE-553): it asks a person to allow a command, at any moment of a session.
//! Watched for hours, over conversations that may quote it, it is recognized by
//! its whole shape at the bottom of the screen, never by its words alone.

use super::dialogs::choice;

/// The question, a line of its own (or two, on a narrow terminal).
const QUESTION: &str = "do you want to proceed?";

/// What the footer under the choices always holds.
const CANCEL: &str = "esc to cancel";

/// The countdown of a question `claude` answers « no » by itself after two
/// minutes: nobody has to come for it.
const COUNTDOWN: &str = "will automatically block this request in";

/// The most lines the footer takes. Measured on one, cut with « … » at 34
/// columns.
const FOOTER_LINES: usize = 3;

/// Whether `lines`, the normalized bottom of a screen, end on the question
/// waiting for a person: the question, its numbered choices from « Yes » to
/// « No », the footer and nothing under it, no countdown.
pub(super) fn on_screen(lines: &[String]) -> bool {
    !lines.join(" ").contains(COUNTDOWN)
        && (0..lines.len()).any(|i| after_question(&lines[i..]).is_some_and(choices_then_footer))
}

/// The lines under the question, when `lines` open on it.
fn after_question(lines: &[String]) -> Option<&[String]> {
    match lines {
        [question, rest @ ..] if question == QUESTION => Some(rest),
        [start, end, rest @ ..] if format!("{start} {end}") == QUESTION => Some(rest),
        _ => None,
    }
}

/// Whether `lines` are the choices, numbered from 1, then the footer alone. A
/// long choice may run over several lines.
fn choices_then_footer(lines: &[String]) -> bool {
    let choices: Vec<(usize, usize, &str)> = lines
        .iter()
        .enumerate()
        .filter_map(|(at, line)| numbered(line).map(|(number, text)| (at, number, text)))
        .collect();
    let [(0, _, first), .., (last_at, _, last)] = choices[..] else {
        return false;
    };
    choices
        .iter()
        .enumerate()
        .all(|(i, (_, number, _))| *number == i + 1)
        && opens_with(first, "yes")
        && opens_with(last, "no")
        && footer(&lines[last_at + 1..])
}

/// The number and the text of a choice (`❯ 2. no`).
fn numbered(line: &str) -> Option<(usize, &str)> {
    let (number, text) = choice(line).split_once(". ")?;
    Some((number.parse().ok()?, text))
}

/// Whether `text` opens with the whole word `word`.
fn opens_with(text: &str, word: &str) -> bool {
    text.strip_prefix(word)
        .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
}

/// Whether `lines` are the dialog's footer and nothing else. The harness draws
/// its input box in the dialog's place: one under the choices means that the
/// conversation quotes them.
fn footer(lines: &[String]) -> bool {
    let input_box = |line: &String| line.starts_with(['❯', '>', '›']) || line.contains("──");
    lines.len() <= FOOTER_LINES && lines.join(" ").contains(CANCEL) && !lines.iter().any(input_box)
}

#[cfg(test)]
mod tests {
    use crate::domain::probes::{shown_dialog, DialogMoment, CLAUDE_DIALOGS};

    macro_rules! screen {
        ($name:literal) => {
            include_str!(concat!(
                "../../../tests/fixtures/dialogs/claude-2.1.358-permission-",
                $name,
                ".txt"
            ))
        };
    }

    fn shown(screen: &str) -> Option<&'static str> {
        shown_dialog(CLAUDE_DIALOGS, screen).map(|d| d.id)
    }

    #[test]
    fn the_question_that_stays_is_recognized_on_its_screens() {
        for screen in [
            // The main agent, a key pressed: no countdown any more, the cursor on « No ».
            screen!("main-120-columns"),
            screen!("main-34-columns"),
            screen!("subagent-120-columns"),
            screen!("subagent-34-columns"),
            // A `permissions.ask` rule of the user's settings.
            screen!("ask-rule-main"),
            screen!("ask-rule-subagent"),
        ] {
            assert_eq!(shown(screen), Some("permission_request"), "{screen}");
        }
        let dialog = shown_dialog(CLAUDE_DIALOGS, screen!("main-120-columns")).unwrap();
        assert_eq!(dialog.moment, DialogMoment::AnyTime);
        assert_eq!(dialog.title, "Claude Code is asking you");
        assert_eq!(
            dialog.text,
            "Allow a command? Open the terminal, read the command, then answer « Yes » or « No »"
        );
        assert_eq!(
            dialog.hint,
            "The node resumes as soon as you answer. If the agent stops after « No », tell it in \
             the terminal what to do instead."
        );
        assert_eq!(dialog.summary, "Claude Code asks whether to run a command");
    }

    #[test]
    fn the_question_that_answers_itself_is_no_dialog() {
        for screen in [
            screen!("countdown-120-columns"),
            screen!("countdown-34-columns"),
        ] {
            assert_eq!(shown(screen), None, "{screen}");
        }
    }

    #[test]
    fn the_question_is_recognized_cut_in_two_and_with_more_choices() {
        let narrow = " Do you want to\n proceed?\n ❯ 1. Yes\n   2. No\n\n esc to cancel\n";
        assert_eq!(shown(narrow), Some("permission_request"));
        let three = " Do you want to proceed?\n ❯ 1. Yes\n   2. Yes, and don\u{2019}t ask again for\n      \
                     echo commands in /tmp/w\n   3. No, and tell Claude what to do\n\n \
                     Esc to cancel · Tab to amend\n";
        assert_eq!(shown(three), Some("permission_request"));
    }

    const INPUT_BOX: &str = "\n────────────────────\n❯ \n────────────────────\n  ⏵⏵ bypass \
                             permissions on (shift+tab to cycle) · esc to cancel\n";

    #[test]
    fn the_question_quoted_by_an_agent_is_no_dialog() {
        let choices = "  Do you want to proceed?\n  ❯ 1. Yes\n    2. No\n";
        for quote in [
            "● It asked « Do you want to proceed? » and waited.\n".to_string(),
            "  Do you want to proceed?\n".to_string(),
            format!("● The screen showed:\n{choices}"),
            format!("● The screen showed:\n{choices}  tab to amend · esc to cancel\n"),
        ] {
            let screen = format!("{quote}{INPUT_BOX}");
            assert_eq!(shown(&screen), None, "{screen}");
        }
        // Quoted above another dialog of the harness.
        let above = format!(
            "{choices}  tab to amend · esc to cancel\n────────\n Colour?\n ❯ 1. Red\n   2. Blue\n \
             Enter to select · Esc to cancel\n"
        );
        assert_eq!(shown(&above), None);
    }

    #[test]
    fn a_screen_that_only_looks_like_it_is_no_dialog() {
        for screen in [
            // No choice, no footer, other choices, choices in another order.
            " Do you want to proceed?\n esc to cancel\n",
            " Do you want to proceed?\n ❯ 1. Yes\n   2. No\n",
            " Do you want to proceed?\n ❯ 1. Yes\n esc to cancel\n",
            " Do you want to proceed?\n ❯ 1. Yesterday\n   2. Nothing\n esc to cancel\n",
            " Do you want to proceed?\n ❯ 2. Yes\n   1. No\n esc to cancel\n",
            " Do you want to proceed?\n Read this first\n ❯ 1. Yes\n   2. No\n esc to cancel\n",
        ] {
            assert_eq!(shown(screen), None, "{screen}");
        }
    }
}
