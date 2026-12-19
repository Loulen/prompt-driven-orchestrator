//! The CHANGELOG is in English and in the user's terms: the binary embeds it
//! for "What's new", read in the UI. So no ticket id (`CORE-158`), no issue
//! number (`#12`) and no French (accents, « » quotes), `## Unreleased`
//! included (`docs/agents/git-flow.md`, the CHANGELOG rule).
//!
//! Read as text from the repository, so the check runs first in `make test`, without
//! compiling the product crate that embeds the file.

const CHANGELOG: &str = "CHANGELOG.md";

/// Standard names share the shape of a ticket id: `UTF-8`, `SHA-256`…
const STANDARD_NAMES: [&str; 6] = ["UTF", "SHA", "ISO", "RFC", "HTTP", "TLS"];

/// French characters: the accents a French sentence can hardly avoid, and the
/// « » quotes.
const FRENCH: [char; 8] = ['é', 'è', 'ê', 'à', 'â', 'ç', '«', '»'];

/// A word shaped like a ticket id: an upper-case prefix of 2 letters or more,
/// a dash, then digits only (`CORE-158`), standard names aside.
fn cites_ticket(line: &str) -> Option<&str> {
    line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .find(|word| {
            let (prefix, number) = word.split_once('-').unwrap_or((word, ""));
            !STANDARD_NAMES.contains(&prefix)
                && prefix.len() >= 2
                && prefix.chars().all(|c| c.is_ascii_uppercase())
                && !number.is_empty()
                && number.chars().all(|c| c.is_ascii_digit())
        })
}

/// A `#` followed by a digit, except an HTML entity (`&#39;`).
fn cites_issue(line: &str) -> bool {
    line.match_indices('#').any(|(i, _)| {
        line[i + 1..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit())
            && !line[..i].ends_with('&')
    })
}

/// The first French character of the line, if any.
fn non_english(line: &str) -> Option<char> {
    line.chars().find(|c| FRENCH.contains(c))
}

/// The lines of a changelog that cite a ticket or an issue, or are not in
/// English: one message per fault, naming the line, the rule and the fix.
fn language_faults(changelog: &str) -> Vec<String> {
    let mut faults = Vec::new();
    for (n, line) in changelog.lines().enumerate() {
        let at = format!("{CHANGELOG} line {}", n + 1);
        if let Some(id) = cites_ticket(line) {
            faults.push(format!(
                "{at}: ticket id {id}: {line}\n  fix: describe the change in the user's terms, without the ticket id"
            ));
        }
        if cites_issue(line) {
            faults.push(format!(
                "{at}: issue number: {line}\n  fix: drop the issue number"
            ));
        }
        if let Some(c) = non_english(line) {
            let fix = if matches!(c, '«' | '»') {
                "write it in English ASCII; for quotes use \"…\" instead of « »"
            } else {
                "write it in English ASCII"
            };
            faults.push(format!("{at}: not English ({c}): {line}\n  fix: {fix}"));
        }
    }
    faults
}

#[test]
fn the_changelog_is_in_english_and_cites_no_ticket() {
    let path = tidy::workspace_root().join(CHANGELOG);
    let changelog =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let faults = language_faults(&changelog);
    assert!(
        faults.is_empty(),
        "the CHANGELOG is read in the UI: English ASCII, no ticket id, no issue number \
         (docs/agents/git-flow.md, CHANGELOG rule)\n{}",
        faults.join("\n")
    );
}

#[test]
fn an_unreleased_entry_follows_the_same_rules() {
    let md = "## Unreleased\n\n- Faster gates (CORE-158)\n- Fixed #12\n- Plus rapide, déjà\n\n## 2.0.0\n";
    let faults = language_faults(md);
    assert_eq!(faults.len(), 3, "{faults:?}");
    assert!(faults[0].starts_with("CHANGELOG.md line 3: ticket id CORE-158"));
    assert!(faults[0].contains("without the ticket id"));
    assert!(faults[1].starts_with("CHANGELOG.md line 4: issue number"));
    assert!(faults[1].contains("drop the issue number"));
    assert!(faults[2].starts_with("CHANGELOG.md line 5: not English (é)"));
    assert!(faults[2].contains("English ASCII"));
}

#[test]
fn a_french_quote_suggests_ascii_quotes() {
    let faults = language_faults("## Unreleased\n\n- Faster gates « x »\n");
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(faults[0].starts_with("CHANGELOG.md line 3: not English («)"));
    assert!(faults[0].contains("use \"…\" instead of « »"));
}

#[test]
fn standard_names_are_not_ticket_ids() {
    let md = "## Unreleased\n\n- UTF-8 names, SHA-256 sums, ISO-8601 and RFC-3339 dates\n- An &#39; entity\n";
    assert_eq!(language_faults(md), Vec::<String>::new());
}
