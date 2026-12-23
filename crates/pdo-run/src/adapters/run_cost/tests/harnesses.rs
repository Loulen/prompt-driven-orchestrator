//! What the harnesses other than Claude Code say of their cost.

use super::bill::follow;

/// Copilot counts its own cost, in a unit with a published price. All its sessions are in one folder: only
/// those the Run started are its own.
#[test]
fn a_session_of_copilot() {
    follow(
        r#"
> node_started a#1 {"harness": "copilot", "session_id": "s1", "model": "gpt-5", "effort": "low"}
> node_started b#1 {"harness": "copilot"}
  a @0, copilot: no cost, because no reported cost reading
    ?gpt-5 ?low: no cost, because no reported cost reading
  b @1, copilot: no cost, because missing session identity
  no total
+ copilot of-nobody-here: {"type":"session.shutdown","data":{"totalNanoAiu":900000000000}}
+ copilot s1: {"type":"session.usage_checkpoint","data":{"totalNanoAiu":5000000000}}
  a @0, copilot: $0.05 reported
    ?gpt-5 ?low: $0.05
  b @1, copilot: no cost, because missing session identity
  total $0.05
    copilot $0.05 reported
"#,
    );
    follow(
        r#"
> node_started a#1 {"harness": "copilot", "session_id": "s1", "model": "gpt-5", "effort": "low"}
+ copilot s1: {"type":"session.model_change","data":{"newModel":"gpt-5.6-sol","reasoningEffort":"medium"}}
+ copilot s1: {"type":"session.usage_checkpoint","data":{"totalNanoAiu":10000000000}}
+ copilot s1: {"type":"session.model_change","data":{"newModel":"claude-sonnet-4-5"}}
+ copilot s1: {"type":"session.shutdown","data":{"totalNanoAiu":25000000000}}
  a @0, copilot: $0.25 reported
    gpt-5.6-sol medium: $0.1
    claude-sonnet-4-5 medium: $0.15
  total $0.25
    copilot $0.25 reported
"#,
    );
}

/// Pi writes its cost in dollars, message by message, unless it does not know the price of its model.
#[test]
fn a_session_of_pi() {
    follow(
        r#"
> node_started a#1 {"harness": "pi", "session_id": "s1", "model": "sonnet", "effort": "medium"}
> node_started b#1 {"harness": "pi", "session_id": "s2", "isolated_worktree": true}
> node_started c#1 {"harness": "pi"}
  a @0, pi: no cost, because no reported cost reading
    ?sonnet ?medium: no cost, because no reported cost reading
  b @1, pi: no cost, because no reported cost reading
  c @2, pi: no cost, because missing session identity
  no total
+ pi s1: {"type":"thinking_level_change","thinkingLevel":"low"}
+ pi s1: {"type":"message","id":"m1","message":{"role":"assistant","model":"glm","provider":"openrouter","usage":{"totalTokens":110,"cost":{"total":0.1}}}}
+ pi s1: {"type":"thinking_level_change","thinkingLevel":"high"}
+ pi s1: {"type":"message","id":"m2","message":{"role":"assistant","model":"glm","provider":"openrouter","usage":{"totalTokens":110,"cost":{"total":0.2}}}}
+ pi nodes/b/iter-1 s2: {"type":"message","id":"m1","message":{"role":"assistant","model":"glm","usage":{"totalTokens":110,"cost":{"total":0.4}}}}
  a @0, pi: $0.3 reported in dollars
    glm low by openrouter: $0.1
    glm high by openrouter: $0.2
  b @1, pi: $0.4 reported in dollars
    glm: $0.4
  c @2, pi: no cost, because missing session identity
  total $0.7
    pi $0.7 reported in dollars
+ pi nodes/b/iter-1 s2: {"type":"message","id":"m2","message":{"role":"assistant","model":"flash","provider":"zhipu","usage":{"totalTokens":110,"cost":{"total":0}}}}
  a @0, pi: $0.3 reported in dollars
    glm low by openrouter: $0.1
    glm high by openrouter: $0.2
  b @1, pi: no cost, because catalogue absent: pi reported tokens without a cost
    glm: no cost, because catalogue absent: pi reported tokens without a cost
    flash by zhipu: no cost, because catalogue absent: pi reported tokens without a cost
  c @2, pi: no cost, because missing session identity
  total $0.3
    pi $0.3 reported in dollars
"#,
    );
}

/// A Run whose harnesses do not all tell their cost has no total, and keeps what each one cost.
#[test]
fn a_harness_that_does_not_tell_its_cost() {
    follow(
        r#"
> node_started a#1 {"harness": "claude", "session_id": "s1"}
> node_started b#1 {"harness": "copilot", "session_id": "s2"}
> node_started c#1 {"harness": "pi", "session_id": "s3"}
+ claude s1: m1 claude-opus-4-8 in 1000000
+ claude s1: m2 mystery in 1000000
+ copilot s2: {"type":"session.shutdown","data":{"totalNanoAiu":100000000000}}
+ pi s3: {"type":"message","id":"m1","message":{"role":"assistant","model":"glm","usage":{"totalTokens":110,"cost":{"total":0.5}}}}
  a @0, claude: $5 derived at least, unpriced mystery
    claude-opus-4-8: $5 estimated, 1000000 in
    mystery: $0 estimated at least, 1000000 in, unpriced mystery
  b @1, copilot: $1 reported
  c @2, pi: $0.5 reported in dollars
    glm: $0.5
  total $6.5 at least, unpriced mystery
    claude $5 derived at least, unpriced mystery
    copilot $1 reported
    pi $0.5 reported in dollars
> node_started d#1 {"harness": "opencode", "model": "claude-opus-4-8"}
> node_started e#1 {"harness": "opencode"}
  a @0, claude: $5 derived at least, unpriced mystery
    claude-opus-4-8: $5 estimated, 1000000 in
    mystery: $0 estimated at least, 1000000 in, unpriced mystery
  b @1, copilot: $1 reported
  c @2, pi: $0.5 reported in dollars
    glm: $0.5
  d @3, opencode: no cost, because harness has no cost source
  e @4, opencode: no cost, because harness has no cost source
  total $0, no cost from opencode
    claude $5 derived at least, unpriced mystery
    copilot $1 reported
    pi $0.5 reported in dollars
"#,
    );
    follow(
        r#"
> node_started d#1 {"harness": "opencode"}
  d @0, opencode: no cost, because harness has no cost source
  total $0, no cost from opencode
"#,
    );
}
