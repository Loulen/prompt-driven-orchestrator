//! The **proposed answers** of a declared wait (CORE-367): `pdo wait-user
//! --option "<choice>"` (repeatable) and `--multi`. The wait carries them; the
//! node's state shows them; the Mode Conversation offers them as chips above
//! the Réponse box — one click sends a choice (or, with `--multi`, the checked
//! ones joined) as the user's Réponse. They go with the wait: its lifting
//! clears them.
//!
//! Pure: the CLI and the daemon both normalise with [`proposed_answers`].

/// At most this many options: the chips hold on one or two lines.
pub const OPTIONS_MAX: usize = 8;

/// An option is a chip's label: capped like a short sentence.
pub const OPTION_MAX_CHARS: usize = 80;

/// What the agent proposes with its wait. `multi` is only ever `true` with at
/// least one option.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProposedAnswers {
    pub options: Vec<String>,
    /// The user may pick several options, sent together.
    pub multi: bool,
}

impl ProposedAnswers {
    pub fn is_empty(&self) -> bool {
        self.options.is_empty()
    }
}

/// `--multi` with no `--option`: nothing to pick several of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MultiWithoutOptions;

/// The sentence of a refused `--multi` without options, the CLI's and the
/// daemon's alike.
pub const MULTI_WITHOUT_OPTIONS_MESSAGE: &str =
    "--multi lets the user pick several of the proposed answers: give them with --option \"<choice>\" (repeatable)";

/// The answers `raw` proposes, normalised: each option on one line, trimmed,
/// capped at [`OPTION_MAX_CHARS`] with an ellipsis; blanks and repeats dropped;
/// the first [`OPTIONS_MAX`] kept. Refused when `multi` is asked with no option
/// left.
pub fn proposed_answers(
    raw: &[String],
    multi: bool,
) -> Result<ProposedAnswers, MultiWithoutOptions> {
    let mut options: Vec<String> = Vec::new();
    for option in raw {
        let one_line = option.split_whitespace().collect::<Vec<_>>().join(" ");
        if one_line.is_empty() {
            continue;
        }
        let label = if one_line.chars().count() <= OPTION_MAX_CHARS {
            one_line
        } else {
            let mut cut: String = one_line.chars().take(OPTION_MAX_CHARS - 1).collect();
            cut.push('…');
            cut
        };
        if !options.contains(&label) {
            options.push(label);
        }
        if options.len() == OPTIONS_MAX {
            break;
        }
    }
    if multi && options.is_empty() {
        return Err(MultiWithoutOptions);
    }
    Ok(ProposedAnswers { options, multi })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn strings(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn options_are_kept_in_order_on_one_line() {
        assert_eq!(
            proposed_answers(
                &strings(&[" Validate ", "Iterate\nnow", "Discuss first"]),
                false
            ),
            Ok(ProposedAnswers {
                options: strings(&["Validate", "Iterate now", "Discuss first"]),
                multi: false,
            })
        );
    }

    #[test]
    fn blanks_and_repeats_are_dropped_and_the_count_is_capped() {
        let many: Vec<String> = (0..12).map(|i| format!("o{i}")).collect();
        assert_eq!(
            proposed_answers(&many, false).unwrap().options.len(),
            OPTIONS_MAX
        );
        assert_eq!(
            proposed_answers(&strings(&["a", "  ", "a", "b"]), true)
                .unwrap()
                .options,
            strings(&["a", "b"])
        );
    }

    #[test]
    fn a_long_option_is_capped_with_an_ellipsis() {
        let long = "x".repeat(200);
        let options = proposed_answers(&[long], false).unwrap().options;
        assert_eq!(options[0].chars().count(), OPTION_MAX_CHARS);
        assert!(options[0].ends_with('…'));
    }

    #[test]
    fn multi_needs_an_option() {
        assert_eq!(proposed_answers(&[], true), Err(MultiWithoutOptions));
        assert_eq!(
            proposed_answers(&strings(&["  "]), true),
            Err(MultiWithoutOptions)
        );
        assert_eq!(proposed_answers(&[], false), Ok(ProposedAnswers::default()));
    }
}
