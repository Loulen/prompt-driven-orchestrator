//! The **Recherche de Runs** (CONTEXT.md): a free text matched **fuzzily**
//! against a Run's name, its Pipeline's name and its id. The same algorithm as
//! the interface's (`frontend/src/app/palette/fuzzy.ts`), held identical by the
//! cases both play (`run_search_cases.json`): a query finds the same Runs in
//! the list the browser filters and in the archived pages the daemon serves.
//!
//! The query's letters must appear in the text in order (its spaces ignored).
//! Each occurrence of its first letter starts an alignment, the next letters
//! taken as early as possible; the best scored alignment wins. A letter scores
//! 1, +3 at a word start, +2 right after the previous one, minus a quarter per
//! letter skipped (at most 4); the text's length costs 0.01 a letter. A match
//! is worth keeping at [`MIN_SCORE_PER_CHAR`] a query letter.

/// Scattered letters are noise: a match averages at least this much per query letter.
pub const MIN_SCORE_PER_CHAR: f64 = 2.0;

/// The query matched against a text.
#[derive(Debug, Clone, PartialEq)]
pub struct FuzzyMatch {
    pub score: f64,
    /// The indexes of the matched letters in the text, in characters.
    pub hits: Vec<usize>,
}

fn is_word_break(c: char) -> bool {
    c.is_whitespace() || matches!(c, '-' | '_' | ':' | '.' | '/' | '·')
}

fn lowered(s: &str) -> Vec<char> {
    s.chars().flat_map(char::to_lowercase).collect()
}

/// `query` matched against `text`; `None` when it does not match.
pub fn fuzzy(query: &str, text: &str) -> Option<FuzzyMatch> {
    let q: Vec<char> = lowered(query)
        .into_iter()
        .filter(|c| !c.is_whitespace())
        .collect();
    let Some(&first) = q.first() else {
        return Some(FuzzyMatch {
            score: 0.0,
            hits: Vec::new(),
        });
    };
    let t = lowered(text);
    let mut best: Option<FuzzyMatch> = None;
    for start in (0..t.len()).filter(|&i| t[i] == first) {
        // Starting later leaves fewer letters: no later start matches either.
        let Some(found) = align_from(&q, &t, start) else {
            break;
        };
        if best.as_ref().is_none_or(|b| found.score > b.score) {
            best = Some(found);
        }
    }
    best
}

/// The alignment of `q` in `t` whose first letter is at `start`.
fn align_from(q: &[char], t: &[char], start: usize) -> Option<FuzzyMatch> {
    let mut hits: Vec<usize> = Vec::with_capacity(q.len());
    let mut score = 0.0;
    let mut from = 0;
    for (k, &c) in q.iter().enumerate() {
        let i = if k == 0 {
            start
        } else {
            from + t[from..].iter().position(|&x| x == c)?
        };
        let word_start = i == 0 || is_word_break(t[i - 1]);
        let consecutive = hits.last().is_some_and(|&last| last + 1 == i);
        let skipped = (i - from).min(4) as f64;
        score += 1.0 + if word_start { 3.0 } else { 0.0 } + if consecutive { 2.0 } else { 0.0 }
            - skipped * 0.25;
        hits.push(i);
        from = i + 1;
    }
    Some(FuzzyMatch {
        score: score - t.len() as f64 * 0.01,
        hits,
    })
}

/// Whether `found`, the match of `query`, is worth keeping.
pub fn is_relevant(found: Option<&FuzzyMatch>, query: &str) -> bool {
    let letters = query.chars().filter(|c| !c.is_whitespace()).count();
    found.is_some_and(|m| m.score >= letters as f64 * MIN_SCORE_PER_CHAR)
}

/// Whether `query` finds a Run named `name`, of the Pipeline `pipeline`, of id
/// `run_id`. A blank query finds every Run.
pub fn finds_run(query: &str, name: Option<&str>, pipeline: &str, run_id: &str) -> bool {
    if query.trim().is_empty() {
        return true;
    }
    [name.unwrap_or_default(), pipeline, run_id]
        .into_iter()
        .any(|text| is_relevant(fuzzy(query, text).as_ref(), query))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    /// One case the interface's copy plays too (`fuzzy.test.ts`).
    #[derive(Deserialize)]
    struct SharedCase {
        query: String,
        text: String,
        hits: Option<Vec<usize>>,
        score: Option<f64>,
        relevant: bool,
    }

    #[test]
    fn plays_the_cases_shared_with_the_interface() {
        let cases: Vec<SharedCase> =
            serde_json::from_str(include_str!("run_search_cases.json")).unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            let found = fuzzy(&case.query, &case.text);
            let what = format!("{:?} in {:?}", case.query, case.text);
            assert_eq!(found.as_ref().map(|m| m.hits.clone()), case.hits, "{what}");
            match (found.as_ref(), case.score) {
                (Some(m), Some(score)) => {
                    assert!((m.score - score).abs() < 1e-6, "{what}: {}", m.score)
                }
                (None, None) => {}
                (m, score) => panic!("{what}: {m:?} against {score:?}"),
            }
            assert_eq!(
                is_relevant(found.as_ref(), &case.query),
                case.relevant,
                "{what}"
            );
        }
    }

    #[test]
    fn finds_a_run_by_its_name_its_pipeline_or_its_id() {
        let id = "20261130-190153-4a98277";
        assert!(finds_run("retro", Some("Retro week 17"), "auto-triage", id));
        assert!(finds_run(
            "loop",
            Some("Retro week 17"),
            "implement-loop",
            id
        ));
        assert!(finds_run("4a98", None, "auto-triage", id));
        assert!(!finds_run("zzz", Some("Retro week 17"), "auto-triage", id));
        assert!(finds_run("  ", None, "auto-triage", id));
    }
}
