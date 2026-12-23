//! What a Run cost, told as bills (`bill.rs` says how to read one).

mod bill;
mod harnesses;
mod loops;
mod sessions;

use pretty_assertions::assert_eq;

use super::*;
use crate::domain::journal::events;
use bill::follow;

/// A message of Claude Code costs its tokens at the list price of its model: what the cache reads is a
/// tenth of the input, what it writes a quarter more, twice as much for an hour.
#[test]
fn every_kind_of_token_has_its_price() {
    follow(
        r#"
> node_started a#1 {"harness": "claude", "session_id": "s1"}
+ claude s1: m1 claude-opus-4-8 in 1000000
  a @0, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  total $5
    claude $5 derived
+ claude s1: m2 claude-opus-4-8 out 1000000
  a @0, claude: $30 derived
    claude-opus-4-8: $30 estimated, 1000000 in 1000000 out
  total $30
    claude $30 derived
+ claude s1: m3 claude-opus-4-8 read 1000000
  a @0, claude: $30.5 derived
    claude-opus-4-8: $30.5 estimated, 1000000 in 1000000 out 1000000 read
  total $30.5
    claude $30.5 derived
+ claude s1: m4 claude-opus-4-8 write 1000000
  a @0, claude: $36.75 derived
    claude-opus-4-8: $36.75 estimated, 1000000 in 1000000 out 1000000 read 1000000 write
  total $36.75
    claude $36.75 derived
+ claude s1: m5 claude-opus-4-8 write 7000000 write-5m 1000000
  a @0, claude: $43 derived
    claude-opus-4-8: $43 estimated, 1000000 in 1000000 out 1000000 read 2000000 write
  total $43
    claude $43 derived
+ claude s1: m6 claude-opus-4-8 write 7000000 write-1h 1000000
  a @0, claude: $53 derived
    claude-opus-4-8: $53 estimated, 1000000 in 1000000 out 1000000 read 3000000 write
  total $53
    claude $53 derived
"#,
    );
}

/// Claude Code writes a message again when it takes a conversation up: it is paid once, whichever
/// session of the Run repeats it.
#[test]
fn a_message_is_paid_once() {
    follow(
        r#"
> node_started a#1 {"harness": "claude", "session_id": "s1"}
> node_started b#1 {"harness": "claude", "session_id": "s2"}
+ claude s1: m1/r1 claude-opus-4-8 in 1000000
+ claude s1: m1/r1 claude-opus-4-8 in 1000000
+ claude s1/subagents/helper: m1/r1 claude-opus-4-8 in 1000000
+ claude s2: m1/r1 claude-opus-4-8 in 1000000
  a @0, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  b @1, claude: $0 derived
  total $5
    claude $5 derived
+ claude s2: m1/r2 claude-opus-4-8 in 1000000
  a @0, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  b @1, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  total $10
    claude $10 derived
+ claude s2: - claude-opus-4-8 in 1000000
+ claude s2: - claude-opus-4-8 in 1000000
  a @0, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  b @1, claude: $15 derived
    claude-opus-4-8: $15 estimated, 3000000 in
  total $20
    claude $20 derived
"#,
    );
    // A torn line, what is no answer of the model, and an answer without a token.
    follow(
        r#"
> node_started a#1 {"harness": "claude", "session_id": "s1"}
+ claude s1: {"type":"assistant","message":{"id":"m1","model":"clauclaude-op
+ claude s1: {"type":"user","message":{"id":"m2","model":"claude-opus-4-8","usage":{"input_tokens":1000000}}}
+ claude s1: {"type":"assistant","isApiErrorMessage":true,"message":{"id":"m3","model":"claude-opus-4-8","usage":{"input_tokens":1000000}}}
+ claude s1: {"type":"assistant","message":{"id":"m4","model":"claude-opus-4-8"}}
+ claude s1: {"type":"assistant","message":{"id":"m5","usage":{"input_tokens":1000000}}}
+ claude s1: m6 <synthetic> in 1000000
+ claude s1: m7 claude-opus-4-8 in 0
  a @0, claude: $0 derived
  total $0
    claude $0 derived
+ claude s1: m7 claude-opus-4-8 out 1000000
  a @0, claude: $25 derived
    claude-opus-4-8: $25 estimated, 1000000 out
  total $25
    claude $25 derived
"#,
    );
}

/// The cost is told by model as the session names it. A model without a price makes the cost a lower
/// bound that names its family.
#[test]
fn the_models_a_session_used() {
    follow(
        r#"
> node_started a#1 {"harness": "claude", "session_id": "s1", "model": "opus", "effort": "high"}
+ claude s1: m1 claude-opus-4-8 in 1000000
+ claude s1: m2 claude-sonnet-5-20260101 in 1000000 out 10
  a @0, claude: $8.00015 derived
    claude-opus-4-8 ?high: $5 estimated, 1000000 in
    claude-sonnet-5-20260101 ?high: $3.00015 estimated, 1000000 in 10 out
  total $8.00015
    claude $8.00015 derived
+ claude s1: m3 claude-fable-9-20260101 in 1000000
+ claude s1: m4 claude-fable-9-20260202 in 1000000
+ claude s1: m5 mystery in 1000000 out 4 read 3 write 2
+ claude s1: m5 mystery in 1000000 out 4 read 3 write 2
  a @0, claude: $8.00015 derived at least, unpriced claude-fable-9 + mystery
    claude-fable-9-20260101 ?high: $0 estimated at least, 1000000 in, unpriced claude-fable-9
    claude-fable-9-20260202 ?high: $0 estimated at least, 1000000 in, unpriced claude-fable-9
    claude-opus-4-8 ?high: $5 estimated, 1000000 in
    claude-sonnet-5-20260101 ?high: $3.00015 estimated, 1000000 in 10 out
    mystery ?high: $0 estimated at least, 1000000 in 4 out 3 read 2 write, unpriced mystery
  total $8.00015 at least, unpriced claude-fable-9 + mystery
    claude $8.00015 derived at least, unpriced claude-fable-9 + mystery
"#,
    );
    // Nothing read yet: the model that was asked for, if one was.
    follow(
        r#"
> node_started a#1 {"harness": "claude", "session_id": "s1", "model": "sonnet", "effort": "medium"}
> node_started b#1 {"harness": "", "session_id": "s2", "model": "", "effort": ""}
  a @0, claude: no cost, because no attributable Claude transcript
    ?sonnet ?medium: no cost, because no attributable Claude transcript
  b @1, claude: no cost, because no attributable Claude transcript
  no total
+ claude s1: m1 <synthetic> in 10
+ claude s2: m1 <synthetic> in 10
  a @0, claude: $0 derived
    ?sonnet ?medium: $0 estimated
  b @1, claude: $0 derived
  total $0
    claude $0 derived
"#,
    );
}

/// The cost kept in memory is the one of a table of prices, of a log and of a home folder. The bills
/// above check it when a session writes.
#[test]
fn another_table_of_prices_is_another_cost() {
    let home = tempfile::tempdir().unwrap();
    let stores = HarnessStores::from_home(home.path());
    let run_dir = home.path().join("repo/.pdo/runs/run-1");
    let project = home
        .path()
        .join(cc_project_dirname(&run_dir.join("worktree")));
    std::fs::create_dir_all(&project).unwrap();
    let answer = r#"{"type":"assistant","message":{"id":"m1","model":"x","usage":{"input_tokens":1000000}}}"#;
    std::fs::write(project.join("s1.jsonl"), answer).unwrap();
    let log = events(r#"> node_started a#1 {"session_id": "s1"}"#);
    let usd = |price: f64, fingerprint| {
        let table = crate::domain::prices::ParsedTier::of(&[("x", price, 0.0)]);
        let prices = PriceTable::resolve(table, Default::default(), fingerprint);
        let bill = compute_run_cost_breakdown_cached(
            &log,
            home.path(),
            &stores,
            &run_dir,
            "run-1",
            &prices,
        );
        bill.cost.unwrap().usd
    };
    assert_eq!([usd(1.0, 1), usd(2.0, 2), usd(1.0, 1)], [1.0, 2.0, 1.0]);
    // The same table again: nothing is read.
    assert_eq!(usd(9.0, 2), 2.0);
}
