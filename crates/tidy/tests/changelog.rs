//! The CHANGELOG is in English and in the user's terms: the binary embeds it
//! for "What's new", read in the UI. So no ticket id (`CORE-158`), no issue
//! number (`#12`) and no French (accents, « » quotes), in the CHANGELOG and in
//! the fragments of `changelog.d/` the CI of `main` assembles into it
//! (`docs/agents/git-flow.md`, the CHANGELOG rule, ADR-0095). A fragment is
//! `<ticket>-<slug>.md`, opens on a frontmatter with its `level` (and `api` when
//! it touches the extension API) and has an entry; the CHANGELOG has no
//! `## Unreleased` entry any more.
//!
//! Read as text from the repository, so the check runs first in `make test`, without
//! compiling the product crate that embeds the file.

const CHANGELOG: &str = "CHANGELOG.md";
const FRAGMENTS: &str = "changelog.d";
/// The directory's own documentation, not a fragment.
const README: &str = "README.md";
const LEVELS: [&str; 3] = ["patch", "minor", "major"];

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

/// The first ADR draft the line cites (`draft-<slug>`): the release numbers it
/// and rewrites the citation into `ADR-NNNN`, which the ticket-id rule refuses.
fn cites_draft(line: &str) -> Option<&str> {
    line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .find(|word| {
            word.strip_prefix("draft-")
                .and_then(|slug| slug.chars().next())
                .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// The first French character of the line, if any.
fn non_english(line: &str) -> Option<char> {
    line.chars().find(|c| FRENCH.contains(c))
}

/// The lines of a changelog that cite a ticket or an issue, or are not in
/// English: one message per fault, naming the line, the rule and the fix.
fn language_faults(changelog: &str) -> Vec<String> {
    language_faults_in(CHANGELOG, changelog, 0)
}

/// [`language_faults`] for `text`, the lines of `file` from `first` (0-based) on.
fn language_faults_in(file: &str, text: &str, first: usize) -> Vec<String> {
    let mut faults = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let at = format!("{file} line {}", first + n + 1);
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
        if let Some(draft) = cites_draft(line) {
            faults.push(format!(
                "{at}: ADR draft {draft}: {line}\n  fix: the release numbers it, cite no ADR in the entry"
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

/// A `## Unreleased` heading: written under the former model, it has no level.
fn unreleased_faults(changelog: &str) -> Vec<String> {
    changelog
        .lines()
        .enumerate()
        .filter(|(_, line)| *line == "## Unreleased" || line.starts_with("## Unreleased · "))
        .map(|(n, _)| {
            format!(
                "{CHANGELOG} line {}: a ## Unreleased entry has no semver level\n  \
                 fix: make unreleased-to-fragment NAME=<ticket>-<slug> LEVEL=patch|minor|major",
                n + 1
            )
        })
        .collect()
}

/// A fragment's name: `<TICKET>-<number>-<slug>.md`, the slug in lower-case
/// words joined by dashes.
fn fragment_name_ok(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".md") else {
        return false;
    };
    let mut parts = stem.split('-');
    let prefix = parts.next().unwrap_or("");
    let number = parts.next().unwrap_or("");
    let slug: Vec<&str> = parts.collect();
    prefix
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_uppercase())
        && prefix
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
        && !slug.is_empty()
        && slug.iter().all(|w| {
            !w.is_empty()
                && w.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// The faults of one fragment: its name, its frontmatter, its entry, and the
/// language of the entry.
fn fragment_faults(name: &str, text: &str) -> Vec<String> {
    let at = format!("{FRAGMENTS}/{name}");
    let mut faults = Vec::new();
    if !fragment_name_ok(name) {
        faults.push(format!(
            "{at}: bad name\n  fix: name it <ticket>-<slug>.md, such as CORE-12-faster-gates.md"
        ));
    }
    let text = text.replace("\r\n", "\n");
    let Some(rest) = text.strip_prefix("---\n") else {
        faults.push(format!(
            "{at}: no frontmatter\n  fix: open it with ---, a line level: patch|minor|major, then ---"
        ));
        return faults;
    };
    let Some((front, body)) = rest.split_once("\n---\n") else {
        faults.push(format!(
            "{at}: the frontmatter is not closed\n  fix: end it with a line ---"
        ));
        return faults;
    };
    let mut level = false;
    for line in front.lines().filter(|l| !l.trim().is_empty()) {
        match line.split_once(':').map(|(k, v)| (k.trim(), v.trim())) {
            Some((key @ ("level" | "api"), value)) if LEVELS.contains(&value) => {
                level |= key == "level";
            }
            Some((key @ ("level" | "api"), value)) => faults.push(format!(
                "{at}: {key}: {value}\n  fix: patch, minor or major"
            )),
            _ => faults.push(format!(
                "{at}: unknown frontmatter line \"{line}\"\n  fix: only level and api"
            )),
        }
    }
    if !level {
        faults.push(format!(
            "{at}: no level\n  fix: add a line level: patch|minor|major to the frontmatter"
        ));
    }
    if body.trim().is_empty() {
        faults.push(format!(
            "{at}: empty entry\n  fix: write what the change brings below the frontmatter"
        ));
    }
    // The body starts after `---`, the frontmatter's lines and the closing `---`.
    let first = front.lines().count() + 2;
    faults.extend(language_faults_in(&at, body, first));
    faults
}

#[test]
fn the_changelog_has_no_unreleased_entry() {
    let path = tidy::workspace_root().join(CHANGELOG);
    let changelog =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let faults = unreleased_faults(&changelog);
    assert!(
        faults.is_empty(),
        "an entry goes to a fragment of changelog.d/ (ADR-0095)\n{}",
        faults.join("\n")
    );
}

#[test]
fn every_fragment_has_a_name_a_level_and_an_english_entry() {
    let dir = tidy::workspace_root().join(FRAGMENTS);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return; // every fragment released: the CI deleted them all
    };
    let mut faults = Vec::new();
    for entry in entries {
        let entry = entry.expect("read changelog.d");
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == README || !name.ends_with(".md") {
            continue;
        }
        let text = std::fs::read_to_string(entry.path())
            .unwrap_or_else(|e| panic!("read {}: {e}", entry.path().display()));
        faults.extend(fragment_faults(&name, &text));
    }
    assert!(
        faults.is_empty(),
        "a changelog fragment declares its semver level and is read in the UI once released \
         (changelog.d/README.md)\n{}",
        faults.join("\n")
    );
}

#[test]
fn a_valid_fragment_has_no_fault() {
    let md = "---\nlevel: minor\napi: patch\n---\n\n- Faster gates.\n";
    assert_eq!(
        fragment_faults("CORE-12-faster-gates.md", md),
        Vec::<String>::new()
    );
}

#[test]
fn a_fragment_without_its_level_or_with_a_bad_name_is_refused() {
    let faults = fragment_faults("Faster.md", "---\napi: huge\ntitle: x\n---\n\n");
    let starts: Vec<&str> = faults
        .iter()
        .map(|f| f.split(':').nth(1).unwrap_or("").trim())
        .collect();
    assert_eq!(faults.len(), 5, "{faults:?}");
    assert_eq!(
        starts,
        [
            "bad name\n  fix",
            "api",
            "unknown frontmatter line \"title",
            "no level\n  fix",
            "empty entry\n  fix"
        ]
    );
    assert!(fragment_faults("CORE-1-a.md", "- x\n")[0].contains("no frontmatter"));
    assert!(fragment_faults("CORE-1-a.md", "---\nlevel: patch\n- x\n")[0].contains("not closed"));
}

#[test]
fn a_fragment_entry_follows_the_changelog_rules_with_its_line() {
    let faults = fragment_faults(
        "CORE-1-a.md",
        "---\nlevel: patch\n---\n\n- Fixed (CORE-158)\n",
    );
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(faults[0].starts_with("changelog.d/CORE-1-a.md line 5: ticket id CORE-158"));
}

#[test]
fn an_unreleased_entry_is_refused() {
    let faults = unreleased_faults("# Changelog\n\n## Unreleased · Next\n\n- a\n\n## 2.0.0\n");
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(faults[0].starts_with("CHANGELOG.md line 3: a ## Unreleased entry"));
    assert!(faults[0].contains("make unreleased-to-fragment"));
    assert!(unreleased_faults("## 2.0.0\n\n- the Unreleased section\n").is_empty());
}

#[test]
fn an_entry_follows_the_same_rules() {
    let md =
        "## 2.1.0\n\n- Faster gates (CORE-158)\n- Fixed #12\n- Plus rapide, déjà\n\n## 2.0.0\n";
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
fn an_entry_cites_no_adr_draft() {
    let faults = fragment_faults(
        "CORE-1-a.md",
        "---\nlevel: patch\n---\n\n- A rule, see ADR draft-new-rule.\n",
    );
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(faults[0].starts_with("changelog.d/CORE-1-a.md line 5: ADR draft draft-new-rule"));
    assert!(faults[0].contains("cite no ADR"));
    // A path pattern names no draft.
    assert!(language_faults("- a draft (`docs/adr/draft-<slug>.md`)\n").is_empty());
}

#[test]
fn a_french_quote_suggests_ascii_quotes() {
    let faults = language_faults("## 2.1.0\n\n- Faster gates « x »\n");
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(faults[0].starts_with("CHANGELOG.md line 3: not English («)"));
    assert!(faults[0].contains("use \"…\" instead of « »"));
}

#[test]
fn standard_names_are_not_ticket_ids() {
    let md =
        "## 2.1.0\n\n- UTF-8 names, SHA-256 sums, ISO-8601 and RFC-3339 dates\n- An &#39; entity\n";
    assert_eq!(language_faults(md), Vec::<String>::new());
}
