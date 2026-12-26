//! The **keys that answer a native question** in its dialog (CORE-366): what a
//! click on a card of the Mode Conversation types into the session, the way a
//! person at the terminal would. The dialog is the harness's own TUI, so the
//! sequence is a detail of the harness, measured on its pinned version and
//! locked by the tests below.

use crate::domain::transcript::QuestionItem;

/// How a harness's question dialog is driven from the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestionDialog {
    /// Claude Code's `AskUserQuestion` (measured on 2.1.332): one tab per
    /// question, its options numbered from 1, then « Type something » and,
    /// for a multiple choice, a « Submit » / « Next » row. A digit picks a
    /// single-choice option and moves on (to the next tab, or closes a lone
    /// question); on a multiple choice it toggles the box and the cursor stays.
    /// Once the last tab is answered, a dialog of several questions, or with a
    /// multiple choice, shows « Review your answers »: `1` submits.
    ///
    /// A single choice whose options carry a `preview` (measured on 2.1.336,
    /// CORE-542) is drawn side by side with the preview: its digit only moves
    /// the cursor and Enter picks, and it has no « Type something » row (only
    /// notes on an option). A multiple choice ignores previews.
    ClaudeTabs,
}

/// One keystroke into a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Keystroke {
    /// A key by its tmux name (`Down`, `Enter`, `1`).
    Key(&'static str),
    /// Text typed literally.
    Text(String),
}

/// A person's answer to one question: the options picked (0-based) and the
/// text written in « Other », if any.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestionAnswer {
    pub choices: Vec<usize>,
    pub other: Option<String>,
}

/// The longest text an « Other » answer types.
pub const OTHER_MAX_CHARS: usize = 2000;

const DIGITS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];

/// The keys PDO presses in a session, by their tmux name: an answer's, a
/// Profil de saisie's (`registry::InputProfile`), and an interrupt's.
const KEYS: [&str; 18] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "Down", "Enter", "End", "BSpace", "C-j", "C-u",
    "S-Enter", "M-Enter", "Escape",
];

impl Keystroke {
    /// The key the harnesses read as « stop the current turn ».
    pub const INTERRUPT: Keystroke = Keystroke::Key("Escape");

    /// The key named `name` when PDO may press it: how a keystroke
    /// crosses a process boundary by name and comes back a [`Keystroke::Key`].
    pub fn named(name: &str) -> Option<Keystroke> {
        KEYS.iter().find(|k| **k == name).map(|k| Keystroke::Key(k))
    }
}

impl QuestionDialog {
    /// The keystrokes that answer `questions` with `answers` in this dialog,
    /// or why the answers do not fit the questions (nothing is typed then).
    pub fn answer_keys(
        self,
        questions: &[QuestionItem],
        answers: &[QuestionAnswer],
    ) -> Result<Vec<Keystroke>, String> {
        let answers = checked(questions, answers)?;
        match self {
            QuestionDialog::ClaudeTabs => Ok(claude_tabs(questions, &answers)),
        }
    }
}

/// The answers, checked against the questions, each « Other » on one line.
fn checked(
    questions: &[QuestionItem],
    answers: &[QuestionAnswer],
) -> Result<Vec<QuestionAnswer>, String> {
    if answers.len() != questions.len() {
        return Err(format!(
            "{} answer(s) for {} question(s): answer each question once",
            answers.len(),
            questions.len()
        ));
    }
    questions
        .iter()
        .zip(answers)
        .enumerate()
        .map(|(i, (question, answer))| {
            let n = i + 1;
            // The dialog numbers its rows with one digit: the options and « Type something »
            // (none beside previews).
            let rows = question.options.len() + usize::from(!shows_previews(question));
            if rows > DIGITS.len() {
                return Err(format!(
                    "question {n} lists too many options to answer by key"
                ));
            }
            let other = answer
                .other
                .as_deref()
                .map(|t| t.replace(['\r', '\n', '\t'], " ").trim().to_string())
                .filter(|t| !t.is_empty());
            if other
                .as_ref()
                .is_some_and(|t| t.chars().count() > OTHER_MAX_CHARS)
            {
                return Err(format!(
                    "the answer to question {n} is over {OTHER_MAX_CHARS} characters"
                ));
            }
            let mut choices = answer.choices.clone();
            choices.sort_unstable();
            choices.dedup();
            if let Some(bad) = choices.iter().find(|c| **c >= question.options.len()) {
                return Err(format!(
                    "question {n} has no option {} (it lists {})",
                    bad + 1,
                    question.options.len()
                ));
            }
            if choices.is_empty() && other.is_none() {
                return Err(format!("question {n} has no answer"));
            }
            if other.is_some() && shows_previews(question) {
                return Err(format!(
                    "question {n} shows previews: its dialog takes an option, not your own answer"
                ));
            }
            if !question.multi_select && choices.len() + usize::from(other.is_some()) > 1 {
                return Err(format!(
                    "question {n} takes one answer: an option, or your own"
                ));
            }
            Ok(QuestionAnswer { choices, other })
        })
        .collect()
}

/// Whether Claude Code draws `question` with its options' previews: a single
/// choice where at least one option has one.
fn shows_previews(question: &QuestionItem) -> bool {
    !question.multi_select && question.options.iter().any(|o| o.preview.is_some())
}

fn claude_tabs(questions: &[QuestionItem], answers: &[QuestionAnswer]) -> Vec<Keystroke> {
    use Keystroke::{Key, Text};
    let mut keys = Vec::new();
    for (question, answer) in questions.iter().zip(answers) {
        if shows_previews(question) {
            // The digit moves the cursor; Enter picks.
            keys.extend([Key(DIGITS[answer.choices[0]]), Key("Enter")]);
            continue;
        }
        let options = question.options.len();
        // « Type something » is the row after the options.
        let type_row = DIGITS[options];
        if !question.multi_select {
            match &answer.other {
                // Its digit puts the cursor in the field; Enter answers.
                Some(text) => keys.extend([Key(type_row), Text(text.clone()), Key("Enter")]),
                None => keys.push(Key(DIGITS[answer.choices[0]])),
            }
            continue;
        }
        // The cursor stays on the first row while the digits toggle the boxes.
        keys.extend(answer.choices.iter().map(|c| Key(DIGITS[*c])));
        let downs_to_submit = match &answer.other {
            Some(text) => {
                keys.push(Key(type_row));
                keys.extend(std::iter::repeat_n(Key("Down"), options));
                keys.push(Text(text.clone()));
                1
            }
            None => options + 1,
        };
        keys.extend(std::iter::repeat_n(Key("Down"), downs_to_submit));
        keys.push(Key("Enter"));
    }
    if questions.len() > 1 || questions.iter().any(|q| q.multi_select) {
        // « Review your answers »: 1. Submit answers.
        keys.push(Key("1"));
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::Keystroke::{Key, Text};
    use super::*;
    use crate::domain::transcript::QuestionOption;

    fn question(options: usize, multi_select: bool) -> QuestionItem {
        QuestionItem {
            header: String::new(),
            question: format!("q{options}{multi_select}?"),
            multi_select,
            options: (0..options)
                .map(|i| QuestionOption {
                    label: format!("o{i}"),
                    description: String::new(),
                    preview: None,
                })
                .collect(),
        }
    }

    fn with_previews(options: usize, multi_select: bool) -> QuestionItem {
        let mut item = question(options, multi_select);
        item.options[0].preview = Some("| a |\n|---|\n| 1 |".into());
        item
    }

    fn pick(choices: &[usize]) -> QuestionAnswer {
        QuestionAnswer {
            choices: choices.to_vec(),
            other: None,
        }
    }

    fn other(text: &str) -> QuestionAnswer {
        QuestionAnswer {
            choices: Vec::new(),
            other: Some(text.into()),
        }
    }

    fn keys(questions: &[QuestionItem], answers: &[QuestionAnswer]) -> Vec<Keystroke> {
        QuestionDialog::ClaudeTabs
            .answer_keys(questions, answers)
            .unwrap()
    }

    #[test]
    fn a_lone_single_choice_is_one_digit_and_closes_the_dialog() {
        assert_eq!(keys(&[question(3, false)], &[pick(&[2])]), vec![Key("3")]);
        assert_eq!(Keystroke::named("Down"), Some(Key("Down")));
        assert_eq!(Keystroke::named("C-c"), None);
        assert_eq!(Keystroke::named("Escape"), Some(Keystroke::INTERRUPT));
    }

    #[test]
    fn a_lone_single_choice_answered_in_other_types_then_enters() {
        assert_eq!(
            keys(&[question(2, false)], &[other("my own\nanswer")]),
            vec![Key("3"), Text("my own answer".into()), Key("Enter")]
        );
    }

    #[test]
    fn a_multiple_choice_toggles_then_submits_from_its_last_row_then_reviews() {
        assert_eq!(
            keys(&[question(3, true)], &[pick(&[2, 0])]),
            vec![
                Key("1"),
                Key("3"),
                Key("Down"),
                Key("Down"),
                Key("Down"),
                Key("Down"),
                Key("Enter"),
                Key("1")
            ]
        );
    }

    #[test]
    fn a_multiple_choice_with_other_checks_the_row_then_types_in_it() {
        let answer = QuestionAnswer {
            choices: vec![0],
            other: Some("extra 2 note".into()),
        };
        assert_eq!(
            keys(&[question(2, true)], &[answer]),
            vec![
                Key("1"),
                Key("3"),
                Key("Down"),
                Key("Down"),
                Text("extra 2 note".into()),
                Key("Down"),
                Key("Enter"),
                Key("1")
            ]
        );
    }

    #[test]
    fn several_questions_answer_tab_after_tab_then_review() {
        assert_eq!(
            keys(
                &[question(2, false), question(2, false)],
                &[pick(&[1]), pick(&[0])]
            ),
            vec![Key("2"), Key("1"), Key("1")]
        );
    }

    #[test]
    fn a_single_choice_with_previews_moves_to_its_option_then_enters() {
        assert_eq!(
            keys(&[with_previews(3, false)], &[pick(&[1])]),
            vec![Key("2"), Key("Enter")]
        );
        assert_eq!(
            keys(
                &[with_previews(2, false), question(2, false)],
                &[pick(&[0]), pick(&[1])]
            ),
            vec![Key("1"), Key("Enter"), Key("2"), Key("1")]
        );
    }

    #[test]
    fn a_multiple_choice_ignores_previews() {
        assert_eq!(
            keys(&[with_previews(1, true)], &[pick(&[0])]),
            keys(&[question(1, true)], &[pick(&[0])])
        );
    }

    #[test]
    fn a_question_with_previews_takes_no_answer_of_ones_own() {
        let refused = QuestionDialog::ClaudeTabs
            .answer_keys(&[with_previews(2, false)], &[other("mine")])
            .unwrap_err();
        assert!(refused.contains("previews"), "{refused}");
    }

    #[test]
    fn answers_that_do_not_fit_the_questions_type_nothing() {
        let dialog = QuestionDialog::ClaudeTabs;
        let one = [question(2, false)];
        assert!(dialog.answer_keys(&one, &[]).is_err());
        assert!(dialog.answer_keys(&one, &[pick(&[])]).is_err());
        assert!(dialog.answer_keys(&one, &[other("  ")]).is_err());
        assert!(dialog.answer_keys(&one, &[pick(&[2])]).is_err());
        assert!(dialog.answer_keys(&one, &[pick(&[0, 1])]).is_err());
        let both = QuestionAnswer {
            choices: vec![0],
            other: Some("x".into()),
        };
        assert!(dialog.answer_keys(&one, &[both]).is_err());
        assert!(dialog
            .answer_keys(&one, &[other(&"x".repeat(OTHER_MAX_CHARS + 1))])
            .is_err());
        assert!(dialog
            .answer_keys(&[question(9, false)], &[pick(&[0])])
            .is_err());
        assert_eq!(
            dialog.answer_keys(&[with_previews(9, false)], &[pick(&[8])]),
            Ok(vec![Key("9"), Key("Enter")])
        );
    }
}
