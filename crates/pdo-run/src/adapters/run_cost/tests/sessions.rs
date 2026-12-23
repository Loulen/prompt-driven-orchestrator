//! Which node a session of Claude Code is put on.

use pretty_assertions::assert_eq;

use super::super::as_read_from;
use super::bill::follow;
use crate::domain::event::Event;
use crate::domain::journal::events;

/// A session is found by its id, in the folder its node worked in. What its sub-agents cost is its own.
#[test]
fn whose_session_it_is() {
    follow(
        r#"
> node_started alone#2 {"harness": "claude", "session_id": "s1", "isolated_worktree": true}
> node_started shared#1 {"harness": "claude", "session_id": "s2", "isolated_worktree": false}
+ claude nodes/alone/iter-2 s1: m1 claude-opus-4-8 in 1000000
+ claude nodes/alone/iter-2 s1/subagents/helper: m2 claude-opus-4-8 in 2000000
+ claude s2: m3 claude-opus-4-8 in 4000000
  alone @0, claude: $15 derived
    claude-opus-4-8: $15 estimated, 3000000 in
  shared @1, claude: $20 derived
    claude-opus-4-8: $20 estimated, 4000000 in
  total $35
    claude $35 derived
+ claude nodes/alone/iter-1 s1: m4 claude-opus-4-8 in 100000
+ claude s1: m5 claude-opus-4-8 in 100000
+ claude s2/other/helper: m6 claude-opus-4-8 in 100000
+ claude run-10:worktree s2: m7 claude-opus-4-8 in 8000000
  alone @0, claude: $15 derived
    claude-opus-4-8: $15 estimated, 3000000 in
  shared @1, claude: $20 derived
    claude-opus-4-8: $20 estimated, 4000000 in
  unassigned, claude: $1.5 derived, 0 of 0 read, because Claude transcript cannot be matched to a node or infrastructure
    claude-opus-4-8: $1.5 estimated, 0 sessions, 300000 in
  total $36.5
    claude $36.5 derived
"#,
    );
    // What a start does not say, the pipeline of the Run says. `merge` is a type of node that only old
    // Runs have.
    follow(
        r#"
> run_started {"node_defs": [{"id": "alone", "node_type": "agent", "isolated_worktree": true}, {"id": "moved", "isolated_worktree": true}, {"id": "shared", "node_type": "agent"}, {"id": "build", "node_type": "script"}]}
> node_started alone#1 {"session_id": "s1"}
> node_started moved#1 {"session_id": "s2", "isolated_worktree": false}
> node_started shared#1 {"session_id": "s3"}
> node_started build#1
> node_started other#1 {"session_id": "s4", "node_type": "script"}
> node_started gather#1 {"session_id": "s5", "node_type": "merge"}
+ claude nodes/alone/iter-1 s1: m1 claude-opus-4-8 in 1000000
+ claude s2: m2 claude-opus-4-8 in 1000000
+ claude s3: m3 claude-opus-4-8 in 1000000
+ claude s5: m5 claude-opus-4-8 in 1000000
  alone @1, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  moved @2, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  shared @3, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  gather @6, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  total $20
    claude $20 derived
"#,
    );
    // Without a repository, every node works in the same folder.
    follow(
        r#"
> run_started {"no_repo": true}
> node_started a#1 {"session_id": "s1", "isolated_worktree": true}
> node_started b#1 {"session_id": "s2"}
+ claude work s1: m1 claude-opus-4-8 in 1000000
+ claude work s2: m2 claude-opus-4-8 in 1000000
  a @1, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  b @2, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  total $10
    claude $10 derived
"#,
    );
}

/// A session that starts again under its id is one session; under another id, it is another one.
#[test]
fn a_node_started_twice() {
    follow(
        r#"
> node_started a#1 {"harness": "claude", "session_id": "s1"}
> node_started a#1 {"harness": "claude", "session_id": "s1"}
> node_started b#1 {"harness": "copilot", "session_id": "s1"}
> node_started b#1 {"harness": "copilot", "session_id": "s2"}
> node_started b#1 {"harness": "copilot", "session_id": "s2"}
+ claude s1: m1 claude-opus-4-8 in 1000000
+ copilot s1: {"type":"session.shutdown","data":{"totalNanoAiu":100000000000}}
+ copilot s2: {"type":"session.shutdown","data":{"totalNanoAiu":200000000000}}
  a @0, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  b @2, copilot: $1 reported
  b @3, copilot: $2 reported
  total $8
    claude $5 derived
    copilot $3 reported
"#,
    );
}

/// Older Runs did not write the id of a session. In its own folder, the first start of a lap has it
/// all; in the folder they share, nobody can tell whose it is.
#[test]
fn a_start_without_a_session_id() {
    follow(
        r#"
> run_started
> node_started a#1 {"isolated_worktree": true}
> node_started a#1 {"isolated_worktree": true}
> node_started a#2 {"isolated_worktree": true}
+ claude nodes/a/iter-1 x1: m1 claude-opus-4-8 in 1000000
+ claude nodes/a/iter-1 x2: m2 claude-opus-4-8 in 2000000
+ claude nodes/a/iter-2 x3: m3 claude-opus-4-8 in 4000000
  a @1, claude: $15 derived
    claude-opus-4-8: $15 estimated, 3000000 in
  a @2, claude: no cost, because cost not separable from an earlier start in the same iteration
  a @3, claude: $20 derived
    claude-opus-4-8: $20 estimated, 4000000 in
  total $35
    claude $35 derived
"#,
    );
    follow(
        r#"
> run_started
> node_started a#1 {"model": "opus"}
> node_started a#1
+ claude x1: m1 claude-opus-4-8 in 1000000
+ claude x1: m2 claude-fable-9 in 1000000
  a @1, claude: no cost, because no attributable Claude transcript
    ?opus: no cost, because no attributable Claude transcript
  a @2, claude: no cost, because no attributable Claude transcript
  infrastructure, claude: no cost, because no attributable infrastructure cost
  unassigned, claude: $5 derived at least, 0 of 0 read, unpriced claude-fable-9, because Claude transcript cannot be matched to a node or infrastructure
    claude-fable-9: $0 estimated at least, 0 sessions, 1000000 in, unpriced claude-fable-9
    claude-opus-4-8: $5 estimated, 0 sessions, 1000000 in
  total $5 at least, unpriced claude-fable-9
    claude $5 derived at least, unpriced claude-fable-9
"#,
    );
    // Nor, older still, which node it was.
    follow(
        r#"
> node_started {"harness": "claude", "session_id": "s1"}
> node_started {"harness": "pi", "session_id": "s2", "isolated_worktree": true}
> node_started {"harness": "copilot", "session_id": "s3"}
+ copilot s3: {"type":"session.shutdown","data":{"totalNanoAiu":100000000000}}
  (no node) @0, claude: no cost, because missing node identity
  (no node) @1, pi: no cost, because missing node identity
  (no node) @2, copilot: $1 reported
  total $1
    copilot $1 reported
"#,
    );
}

/// The sessions of the Run itself, its Pipeline Manager and what merged its conflicts.
#[test]
fn what_no_node_cost() {
    follow(
        r#"
> run_started {"harness": "claude"}
  no total
> manager_started
> merge_resolver_started
  infrastructure, claude: no cost, 0 of 2 read, because no attributable infrastructure cost
  no total
+ claude boss: m1 claude-opus-4-8 in 400000
+ claude boss: m2 mystery in 10
  infrastructure, claude: $2 derived at least, 2 of 2 read, unpriced mystery
    claude-opus-4-8: $2 estimated, 2 sessions, 400000 in
    mystery: $0 estimated at least, 2 sessions, 10 in, unpriced mystery
  total $2 at least, unpriced mystery
    claude $2 derived at least, unpriced mystery
"#,
    );
    // It started with every Run, and did not say so.
    follow(
        r#"
> run_started {"harness": "copilot"}
> merge_resolver_started
  infrastructure, copilot: no cost, because no attributable infrastructure cost
  no total
+ claude boss: m1 claude-opus-4-8 in 400000
  infrastructure, claude: $2 derived
    claude-opus-4-8: $2 estimated, 400000 in
  total $2
    claude $2 derived
"#,
    );
    follow(
        r#"
> run_started
+ claude boss: m1 claude-opus-4-8 in 400000
  infrastructure, claude: $2 derived
    claude-opus-4-8: $2 estimated, 400000 in
  total $2
    claude $2 derived
"#,
    );
    // A Run whose start was lost: nobody to put it on.
    follow(
        r#"
> node_started a#1 {"harness": "claude", "session_id": "s1"}
+ claude boss: m1 claude-opus-4-8 in 400000
+ claude boss: m2 mystery in 10
  a @0, claude: no cost, because no attributable Claude transcript
  unassigned, claude: $2 derived at least, 0 of 0 read, unpriced mystery, because Claude transcript cannot be matched to a node or infrastructure
    claude-opus-4-8: $2 estimated, 0 sessions, 400000 in
    mystery: $0 estimated at least, 0 sessions, 10 in, unpriced mystery
  total $2 at least, unpriced mystery
    claude $2 derived at least, unpriced mystery
"#,
    );
}

/// An extension may give a node its own Claude folder: its transcript is there.
#[test]
fn a_node_with_its_own_claude_account() {
    follow(
        r#"
> run_started
> node_started a#1 {"harness": "claude", "session_id": "s1"}
> node_started b#1 {"harness": "claude", "session_id": "s2", "claude_config_dir": "~/alice"}
> node_started c#1 {"harness": "claude", "session_id": "s3", "claude_config_dir": " "}
> node_started d#1 {"harness": "claude", "session_id": "s4", "claude_config_dir": "~/alice"}
+ claude s1: m1 claude-opus-4-8 in 1000000
+ claude@alice s2: m2 claude-opus-4-8 in 2000000
+ claude s3: m3 claude-opus-4-8 in 4000000
  a @1, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  b @2, claude: $10 derived
    claude-opus-4-8: $10 estimated, 2000000 in
  c @3, claude: $20 derived
    claude-opus-4-8: $20 estimated, 4000000 in
  d @4, claude: no cost, because no attributable Claude transcript
  total $35
    claude $35 derived
+ claude s2: m4 claude-opus-4-8 in 100000
  a @1, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  b @2, claude: $10 derived
    claude-opus-4-8: $10 estimated, 2000000 in
  c @3, claude: $20 derived
    claude-opus-4-8: $20 estimated, 4000000 in
  d @4, claude: no cost, because no attributable Claude transcript
  infrastructure, claude: $0.5 derived
    claude-opus-4-8: $0.5 estimated, 100000 in
  total $35.5
    claude $35.5 derived
+ claude@alice s4: m5 claude-opus-4-8 in 8000000
  a @1, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  b @2, claude: $10 derived
    claude-opus-4-8: $10 estimated, 2000000 in
  c @3, claude: $20 derived
    claude-opus-4-8: $20 estimated, 4000000 in
  d @4, claude: $40 derived
    claude-opus-4-8: $40 estimated, 8000000 in
  infrastructure, claude: $0.5 derived
    claude-opus-4-8: $0.5 estimated, 100000 in
  total $75.5
    claude $75.5 derived
"#,
    );
    // Read from a copy, all the transcripts are under one folder.
    let log = events(
        r#"
> run_started {"claude_config_dir": "/kept"}
> node_started a#1 {"session_id": "s1", "claude_config_dir": "/alice"}
> node_started b#1 {"session_id": "s2"}
"#,
    );
    let told = |log: &[Event]| -> Vec<String> {
        let payloads = log.iter().filter_map(|event| event.payload.as_ref());
        payloads.map(|payload| payload.to_string()).collect()
    };
    assert_eq!(told(&as_read_from(&log, false)), told(&log));
    assert_eq!(
        told(&as_read_from(&log, true)),
        [
            r#"{"claude_config_dir":"/kept"}"#,
            r#"{"session_id":"s1"}"#,
            r#"{"session_id":"s2"}"#,
        ]
    );
}
