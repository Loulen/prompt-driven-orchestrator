//! The prices in force: those PDO ships, over them the ones it fetched, over them the ones written by
//! hand, model by model.

use pretty_assertions::assert_eq;

use super::*;
use crate::domain::prices::{Price, PriceTier};

/// What the table and the settings page say with these two files, one line each: a price that PDO does
/// not ship, where the fetched ones come from, what is written by hand, and what was refused.
fn told(manual: Option<&str>, fetched: Option<&str>) -> Vec<String> {
    let home = tempfile::tempdir().unwrap();
    let (manual_path, fetched_path) = PriceTable::paths(home.path());
    for (path, text) in [(&manual_path, manual), (&fetched_path, fetched)] {
        if let Some(text) = text {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }
    let table = PriceTable::load(home.path());
    let there = [&manual_path, &fetched_path].map(|path| path.exists());
    let written = [manual.is_some(), fetched.is_some()];
    assert_eq!(there, written, "reading the prices writes no file");
    assert_eq!(
        table.fingerprint() == 0,
        manual.is_none() && fetched.is_none()
    );
    let shipped = PriceTable::builtin();
    for (model, ..) in shipped.resolved_entries() {
        assert!(table.price_for(model).is_some(), "{model} keeps a price");
    }
    let mut out = Vec::new();
    for (model, price, tier) in table.resolved_entries() {
        assert_eq!(table.price_for(model), Some(price));
        assert_eq!(table.tier_of(model), Some(tier));
        if tier == PriceTier::Embedded {
            assert_eq!(shipped.price_for(model), Some(price));
        } else {
            out.push(format!("{model} {} {} {tier:?}", price.input, price.output));
        }
    }
    let state = price_table_state(Some(home.path()));
    let path = |path: &Path| Some(path.to_string_lossy().into_owned());
    assert_eq!(state.manual_path, path(&manual_path));
    assert_eq!(state.fetched_path, path(&fetched_path));
    assert_eq!(state.fetched_rows, table.fetched_prices().len());
    if let (Some(source), Some(at)) = (&state.source, &state.fetched_at) {
        out.push(format!("{} from {source} at {at}", state.fetched_rows));
    }
    if !state.manual_keys.is_empty() {
        out.push(format!("by hand: {}", state.manual_keys.join(", ")));
    }
    let home = home.path().to_string_lossy();
    out.extend(state.reason.map(|reason| reason.replace(&*home, "~")));
    out
}

/// The models PDO has a price for by itself, in dollars per million tokens.
#[test]
fn the_prices_pdo_ships() {
    let table = PriceTable::builtin();
    let shipped = table.resolved_entries().map(|(model, price, tier)| {
        assert_eq!(tier, PriceTier::Embedded);
        format!("{model} {} {}", price.input, price.output)
    });
    assert_eq!(
        shipped.collect::<Vec<_>>(),
        [
            "claude-3-5-haiku 0.8 4",
            "claude-fable-5 10 50",
            "claude-haiku-4-5 1 5",
            "claude-opus-4-0 15 75",
            "claude-opus-4-1 15 75",
            "claude-opus-4-5 5 25",
            "claude-opus-4-6 5 25",
            "claude-opus-4-7 5 25",
            "claude-opus-4-8 5 25",
            "claude-opus-5 5 25",
            "claude-sonnet-4-0 3 15",
            "claude-sonnet-4-5 3 15",
            "claude-sonnet-4-6 3 15",
            "claude-sonnet-5 3 15"
        ]
    );
    let price = |model| {
        table
            .price_for(model)
            .map(|price| (price.input, price.output))
    };
    assert_eq!(
        price("claude-sonnet-4-5-20250929"),
        Some((3.0, 15.0)),
        "without its date"
    );
    assert_eq!(price("claude-sonnet-4-5-2025092"), None);
    assert_eq!(price("claude-sonnet-4-5-2025092x"), None);
    assert_eq!(price("gpt-9"), None);
    assert_eq!(price("<synthetic>"), Some((0.0, 0.0)), "free, not unknown");
}

/// A file changes the prices it names. A row it cannot use is refused by name, and the price below it
/// stays.
#[test]
fn prices_from_files() {
    let fetched = |models: &str| {
        format!(
            r#"{{"schema": "prices-v1", "source": "https://models.dev/api.json", "fetched_at": "2026-07-30T14:12:03Z", "models": {{{models}}}}}"#
        )
    };
    let opus = r#""claude-opus-5": {"input": 6, "output": 26}, "claude-opus-6": {"input": 10, "output": 50}"#;
    assert_eq!(told(None, None), Vec::<String>::new());
    assert_eq!(
        told(None, Some(&fetched(opus))),
        [
            "claude-opus-5 6 26 Fetched",
            "claude-opus-6 10 50 Fetched",
            "2 from https://models.dev/api.json at 2026-07-30T14:12:03Z"
        ]
    );
    assert_eq!(
        told(
            Some("models:\n  claude-opus-5: { input: 4.5, output: 22.5, note: discount }\n  mine: { input: 1, output: 2 }\n"),
            Some(&fetched(opus)),
        ),
        ["claude-opus-5 4.5 22.5 Manual", "claude-opus-6 10 50 Fetched", "mine 1 2 Manual", "2 from https://models.dev/api.json at 2026-07-30T14:12:03Z", "by hand: claude-opus-5, mine"]
    );
    // Rows that cannot be a price: the fetched one stays, or the one PDO ships.
    assert_eq!(
        told(
            Some(
                r#"
models:
  claude-opus-5: { input: 4, output: 20 }
  claude-opus-5-20260501: { input: 5, output: 25 }
  "<synthetic>": { input: 99, output: 99 }
  below: { input: -1, output: 25 }
  below-too: { input: 1, output: -0.1 }
  nan: { input: 5, output: .nan }
  endless: { input: .inf, output: 25 }
  half: { input: 5 }
  words: { input: five, output: 25 }
  bare: 5
  claude-opus-6: { input: -1, output: 50 }
  claude-sonnet-5: { input: 2, output: -10 }
"#
            ),
            Some(&fetched(opus)),
        ),
        ["claude-opus-5 4 20 Manual", "claude-opus-6 10 50 Fetched", "2 from https://models.dev/api.json at 2026-07-30T14:12:03Z", "by hand: claude-opus-5", "price table (#427) — manual price tier (~/.pdo/prices/models.yaml) refused 11 row(s), each falling through to the next tier: `<synthetic>` (`<synthetic>` looks like a Claude Code sentinel (`<synthetic>` is priced $0 above every tier, so such a row could only ever be inert)), `bare` (missing `input`), `below` (input price is negative), `below-too` (output price is negative), `claude-opus-5-20260501` (keys are FAMILY keys and carry no date suffix — write `claude-opus-5` instead), `claude-opus-6` (input price is negative), `claude-sonnet-5` (output price is negative), `endless` (input price is not a finite number), `half` (missing `output`), `nan` (output price is not a finite number), `words` (`input` is not a number)"]
    );
    assert_eq!(
        told(
            None,
            Some(&fetched(
                r#""claude-opus-5": {"input": -5, "output": 25}, "<x>": {"input": 1, "output": 1}, "free": {"input": 0, "output": 0}"#
            ))
        ),
        ["free 0 0 Fetched", "1 from https://models.dev/api.json at 2026-07-30T14:12:03Z", "price table (#427) — fetched price tier (~/.pdo/prices/fetched.json) refused 2 row(s), each falling through to the next tier: `<x>` (`<x>` looks like a Claude Code sentinel (`<synthetic>` is priced $0 above every tier, so such a row could only ever be inert)), `claude-opus-5` (input price is negative)"]
    );
}

/// A file with nothing in it yet is fine when it is written by hand. One that cannot be read counts
/// for nothing, and says so.
#[test]
fn files_without_a_price() {
    for empty in ["", "  \n", "# nothing yet\n", "models:\n", "models: {}\n"] {
        assert_eq!(told(Some(empty), None), Vec::<String>::new(), "{empty:?}");
    }
    assert_eq!(
        told(
            Some("models:\n  - this is: [not, a, map\n"),
            Some("{not json")
        ),
        ["price table (#427) — manual price tier (~/.pdo/prices/models.yaml) is entirely inert: models: invalid type: sequence, expected a map at line 2 column 3 ; fetched price tier (~/.pdo/prices/fetched.json) is entirely inert: key must be a string at line 1 column 2"]
    );
    assert_eq!(told(None, Some(" ")), ["price table (#427) — fetched price tier (~/.pdo/prices/fetched.json) is entirely inert: file is empty"]);
    let rows = r#""models": {"claude-opus-5": {"input": 1, "output": 1}}"#;
    assert_eq!(told(None, Some(&format!("{{{rows}}}"))), ["price table (#427) — fetched price tier (~/.pdo/prices/fetched.json) is entirely inert: unrecognised schema (absent) — expected `prices-v1`; no row is read under a schema this build does not know"]);
    assert_eq!(
        told(
            None,
            Some(&format!(r#"{{"schema": "prices-v99", {rows}}}"#))
        ),
        ["price table (#427) — fetched price tier (~/.pdo/prices/fetched.json) is entirely inert: unrecognised schema `prices-v99` — expected `prices-v1`; no row is read under a schema this build does not know"]
    );
    // Nothing was fetched yet.
    let nothing = r#"{"schema": "prices-v1", "source": "models.dev", "fetched_at": "today"}"#;
    assert_eq!(told(None, Some(nothing)), ["0 from models.dev at today"]);
    // Who fetched it, or when, is not known.
    assert_eq!(
        told(None, Some(&format!(r#"{{"schema": "prices-v1", {rows}}}"#))),
        ["claude-opus-5 1 1 Fetched"]
    );
}

/// Claude Code's own messages stay free whatever a table says, and no home means no file.
#[test]
fn what_no_file_changes() {
    let table = crate::domain::prices::ParsedTier::of(&[("<synthetic>", 99.0, 99.0)]);
    let table = PriceTable::resolve(table, Default::default(), 1);
    let free = Price {
        input: 0.0,
        output: 0.0,
    };
    assert_eq!(table.price_for("<synthetic>"), Some(free));
    assert_eq!(
        price_table_state(None),
        PriceTableState {
            manual_path: None,
            fetched_path: None,
            source: None,
            fetched_at: None,
            fetched_rows: 0,
            manual_keys: Vec::new(),
            reason: Some(
                "HOME is unset, so the price files have no resolvable path — only the prices \
                 compiled into the binary apply"
                    .into()
            ),
        }
    );
}
