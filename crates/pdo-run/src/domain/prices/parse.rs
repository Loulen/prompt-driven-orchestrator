//! Parsing the two disk tiers of the price table, row by row. PURE: the text
//! comes in, the rows and the refusals go out.

use std::collections::BTreeMap;

use super::builtin::SYNTHETIC;
use super::{strip_date_suffix, ParsedTier, Price, Provenance, RejectedRow};

/// The only schema marker `fetched.json` is read under. A document carrying
/// anything else is ENTIRELY inert — never a row read under a schema we do not
/// recognise (precedent: `hash_algo: "semantic-v1"`, `library_store.rs:259-269`).
pub const FETCHED_SCHEMA: &str = "prices-v1";

/// Validate one row's `(input, output)` numbers. Applied to BOTH disk tiers: a
/// `NaN` would poison `usd` *and* serialise to JSON `null` for a frontend that
/// types it `number`, and a negative price would silently deflate a total.
/// **Refuse, never clamp** — `CONTEXT.md:813` forbids silent self-repair, and
/// `PUT /settings` 400s a cap `< 1` rather than clamping it.
pub fn validate_price(input: f64, output: f64) -> Result<Price, String> {
    for (label, v) in [("input", input), ("output", output)] {
        if !v.is_finite() {
            return Err(format!("{label} price is not a finite number"));
        }
        if v < 0.0 {
            return Err(format!("{label} price is negative"));
        }
    }
    Ok(Price { input, output })
}

/// Reject a family key that could never price anything. Shared by both tiers'
/// key checks that are *not* about de-dating.
fn reject_sentinel_key(key: &str) -> Option<String> {
    key.starts_with('<').then(|| {
        format!(
            "`{key}` looks like a Claude Code sentinel (`{SYNTHETIC}` is priced $0 above every \
             tier, so such a row could only ever be inert)"
        )
    })
}

/// Parse the manual tier (`models.yaml`), row by row. PURE.
///
/// Shape — a MAP, not a list of records, so key uniqueness is structural and the
/// file reads as what it is, a sparse patch:
///
/// ```yaml
/// models:
///   claude-opus-4-8: { input: 4.5, output: 22.5 }
/// ```
///
/// An unknown *field* stays ignored (no `deny_unknown_fields` anywhere in this
/// crate).
pub fn parse_manual(text: &str) -> ParsedTier {
    #[derive(serde::Deserialize)]
    struct Doc {
        #[serde(default)]
        models: BTreeMap<String, serde_yaml::Value>,
    }

    // A blank/comment-only file deserialises to YAML null, which is not a `Doc`.
    // That is an empty patch, not a broken one.
    if text.trim().is_empty() {
        return ParsedTier::default();
    }
    let doc: Doc = match serde_yaml::from_str(text) {
        Ok(d) => d,
        Err(e) => {
            return ParsedTier {
                unparseable: Some(e.to_string()),
                ..Default::default()
            }
        }
    };

    let mut tier = ParsedTier::default();
    for (key, value) in doc.models {
        // A dated key would NEVER price anything, and the symptom is
        // indistinguishable from absence. Refuse, do not normalise: stripping
        // would silently collapse two rows the author wanted distinct.
        let family = strip_date_suffix(&key);
        if family != key {
            tier.rejected.push(RejectedRow {
                key: key.clone(),
                why: format!(
                    "keys are FAMILY keys and carry no date suffix — write `{family}` instead"
                ),
            });
            continue;
        }
        if let Some(why) = reject_sentinel_key(&key) {
            tier.rejected.push(RejectedRow { key, why });
            continue;
        }
        // A missing or wrongly-typed field lands here too.
        let num = |field: &str| -> Result<f64, String> {
            value
                .get(field)
                .ok_or_else(|| format!("missing `{field}`"))?
                .as_f64()
                .ok_or_else(|| format!("`{field}` is not a number"))
        };
        match num("input").and_then(|i| num("output").and_then(|o| validate_price(i, o))) {
            Ok(price) => {
                tier.rows.insert(key, price);
            }
            Err(why) => tier.rejected.push(RejectedRow { key, why }),
        }
    }
    tier
}

/// Parse the fetched tier (`fetched.json`). Requires `schema == "prices-v1"`;
/// anything else leaves the tier ENTIRELY inert. PURE.
pub fn parse_fetched(text: &str) -> ParsedTier {
    #[derive(serde::Deserialize)]
    struct Doc {
        schema: Option<String>,
        source: Option<String>,
        fetched_at: Option<String>,
        #[serde(default)]
        models: BTreeMap<String, Price>,
    }

    if text.trim().is_empty() {
        return ParsedTier {
            unparseable: Some("file is empty".to_string()),
            ..Default::default()
        };
    }
    let doc: Doc = match serde_json::from_str(text) {
        Ok(d) => d,
        Err(e) => {
            return ParsedTier {
                unparseable: Some(e.to_string()),
                ..Default::default()
            }
        }
    };
    match doc.schema.as_deref() {
        Some(FETCHED_SCHEMA) => {}
        other => {
            return ParsedTier {
                unparseable: Some(format!(
                    "unrecognised schema {} — expected `{FETCHED_SCHEMA}`; no row is read under a \
                     schema this build does not know",
                    other.map_or("(absent)".to_string(), |s| format!("`{s}`"))
                )),
                ..Default::default()
            }
        }
    }

    let mut tier = ParsedTier {
        provenance: match (doc.source, doc.fetched_at) {
            (Some(source), Some(fetched_at)) => Some(Provenance { source, fetched_at }),
            _ => None,
        },
        ..Default::default()
    };
    // The daemon validated these at write time, so rows are taken as written —
    // except for the numeric guard, which is free and defends a hand-edited file
    // (the name says the daemon owns it, but nothing enforces that).
    for (key, price) in doc.models {
        if let Some(why) = reject_sentinel_key(&key) {
            tier.rejected.push(RejectedRow { key, why });
            continue;
        }
        match validate_price(price.input, price.output) {
            Ok(p) => {
                tier.rows.insert(key, p);
            }
            Err(why) => tier.rejected.push(RejectedRow { key, why }),
        }
    }
    tier
}
