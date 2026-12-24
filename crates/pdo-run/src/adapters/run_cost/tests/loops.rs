//! What a loop of the pipeline cost.

use super::bill::follow;

/// What a loop cost since it was last entered: the sessions of its nodes, whatever their lap.
#[test]
fn what_a_loop_cost() {
    follow(
        r#"
% fix bounded write review
% again bounded review
> node_started before#1 {"harness": "pi", "session_id": "p0"}
+ pi p0: {"type":"message","id":"m1","message":{"role":"assistant","model":"glm","usage":{"totalTokens":110,"cost":{"total":0.5}}}}
  before @0, pi: $0.5 reported in dollars
    glm: $0.5
  loop fix: nothing yet
  loop again: nothing yet
  total $0.5
    pi $0.5 reported in dollars
> node_started write#1 {"harness": "pi", "session_id": "p1"}
+ pi p1: {"type":"message","id":"m1","message":{"role":"assistant","model":"glm","usage":{"totalTokens":110,"cost":{"total":1}}}}
  before @0, pi: $0.5 reported in dollars
    glm: $0.5
  write @1, pi: $1 reported in dollars
    glm: $1
  loop fix: $1, 1 of 1 read
    write: $1, 1 started
  loop again: nothing yet
  total $1.5
    pi $1.5 reported in dollars
> loop_iter_started {"loop_node_id": "fix", "iter": 1}
> loop_iter_started {"loop_node_id": "again", "iter": 3}
> node_started review#1 {"harness": "claude", "session_id": "s1"}
+ claude s1: m1 claude-opus-4-8 in 400000
> loop_iter_started {"loop_node_id": "fix", "iter": 2}
> loop_iter_started {"loop_node_id": "fix", "iter": 2}
> node_started write#2 {"harness": "opencode"}
> node_started review#2 {"harness": "claude", "session_id": "s2"}
+ claude s2: m2 mystery in 1000000
  before @0, pi: $0.5 reported in dollars
    glm: $0.5
  write @1, pi: $1 reported in dollars
    glm: $1
  review @4, claude: $2 derived
    claude-opus-4-8: $2 estimated, 400000 in
  write @7, opencode: no cost, because harness has no cost source
  review @8, claude: $0 derived at least, unpriced mystery
    mystery: $0 estimated at least, 1000000 in, unpriced mystery
  loop fix: $3 estimated at least, 3 of 4 read, unpriced mystery, because harness has no cost source
    write: $1 at least, 2 started
    review: $2 estimated at least, 2 started
  loop again: $2 estimated at least, 2 of 2 read, unpriced mystery
    review: $2 estimated at least, 2 started
  total $0, no cost from opencode
    claude $2 derived at least, unpriced mystery
    pi $1.5 reported in dollars
> loop_iter_started {"loop_node_id": "fix"}
  before @0, pi: $0.5 reported in dollars
    glm: $0.5
  write @1, pi: $1 reported in dollars
    glm: $1
  review @4, claude: $2 derived
    claude-opus-4-8: $2 estimated, 400000 in
  write @7, opencode: no cost, because harness has no cost source
  review @8, claude: $0 derived at least, unpriced mystery
    mystery: $0 estimated at least, 1000000 in, unpriced mystery
  loop fix: nothing yet
  loop again: $2 estimated at least, 2 of 2 read, unpriced mystery
    review: $2 estimated at least, 2 started
  total $0, no cost from opencode
    claude $2 derived at least, unpriced mystery
    pi $1.5 reported in dollars
> node_started write#3 {"harness": "opencode"}
  before @0, pi: $0.5 reported in dollars
    glm: $0.5
  write @1, pi: $1 reported in dollars
    glm: $1
  review @4, claude: $2 derived
    claude-opus-4-8: $2 estimated, 400000 in
  write @7, opencode: no cost, because harness has no cost source
  review @8, claude: $0 derived at least, unpriced mystery
    mystery: $0 estimated at least, 1000000 in, unpriced mystery
  write @10, opencode: no cost, because harness has no cost source
  loop fix: no cost, 0 of 1 read, because harness has no cost source
    write: no cost at least, 1 started
  loop again: $2 estimated at least, 2 of 2 read, unpriced mystery
    review: $2 estimated at least, 2 started
  total $0, no cost from opencode
    claude $2 derived at least, unpriced mystery
    pi $1.5 reported in dollars
> node_started review#3 {"harness": "pi", "session_id": "p2"}
+ pi p2: {"type":"message","id":"m1","message":{"role":"assistant","model":"glm","usage":{"totalTokens":110,"cost":{"total":4}}}}
  before @0, pi: $0.5 reported in dollars
    glm: $0.5
  write @1, pi: $1 reported in dollars
    glm: $1
  review @4, claude: $2 derived
    claude-opus-4-8: $2 estimated, 400000 in
  write @7, opencode: no cost, because harness has no cost source
  review @8, claude: $0 derived at least, unpriced mystery
    mystery: $0 estimated at least, 1000000 in, unpriced mystery
  write @10, opencode: no cost, because harness has no cost source
  review @11, pi: $4 reported in dollars
    glm: $4
  loop fix: $4 at least, 1 of 2 read, because harness has no cost source
    write: no cost at least, 1 started
    review: $4, 1 started
  loop again: $6 estimated at least, 3 of 3 read, unpriced mystery
    review: $6 estimated at least, 3 started
  total $0, no cost from opencode
    claude $2 derived at least, unpriced mystery
    pi $5.5 reported in dollars
"#,
    );
    // Every fan-out over a list is a new entry.
    follow(
        r#"
% each collection translate
> collection_started {"region_id": "each"}
> node_started translate#1 {"harness": "claude", "session_id": "s1"}
> node_started translate#2 {"harness": "claude", "session_id": "s2"}
+ claude s1: m1 claude-opus-4-8 in 1000000
+ claude s2: m2 claude-opus-4-8 in 2000000
> collection_started {"region_id": "other"}
> loop_iter_started {"loop_node_id": "each", "iter": 1}
  translate @1, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  translate @2, claude: $10 derived
    claude-opus-4-8: $10 estimated, 2000000 in
  loop each: $15 estimated, 2 of 2 read
    translate: $15 estimated, 2 started
  total $15
    claude $15 derived
> collection_started {"region_id": "each"}
> node_started translate#1 {"harness": "claude", "session_id": "s3"}
+ claude s3: m3 claude-opus-4-8 in 4000000
  translate @1, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  translate @2, claude: $10 derived
    claude-opus-4-8: $10 estimated, 2000000 in
  translate @6, claude: $20 derived
    claude-opus-4-8: $20 estimated, 4000000 in
  loop each: $20 estimated, 1 of 1 read
    translate: $20 estimated, 1 started
  total $35
    claude $35 derived
"#,
    );
    // So is the pass a Retry of the node before the loop opens, though its laps go on counting.
    follow(
        r#"
% fix bounded write
> loop_iter_started {"loop_node_id": "fix", "iter": 1}
> node_started write#1 {"harness": "claude", "session_id": "s1"}
+ claude s1: m1 claude-opus-4-8 in 1000000
> loop_iter_started {"loop_node_id": "fix", "iter": 2}
> node_started write#2 {"harness": "claude", "session_id": "s2"}
+ claude s2: m2 claude-opus-4-8 in 2000000
  write @1, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  write @3, claude: $10 derived
    claude-opus-4-8: $10 estimated, 2000000 in
  loop fix: $15 estimated, 2 of 2 read
    write: $15 estimated, 2 started
  total $15
    claude $15 derived
> loop_iter_started {"loop_node_id": "fix", "iter": 3, "relap_from": 2}
> node_started write#3 {"harness": "claude", "session_id": "s3"}
+ claude s3: m3 claude-opus-4-8 in 4000000
  write @1, claude: $5 derived
    claude-opus-4-8: $5 estimated, 1000000 in
  write @3, claude: $10 derived
    claude-opus-4-8: $10 estimated, 2000000 in
  write @5, claude: $20 derived
    claude-opus-4-8: $20 estimated, 4000000 in
  loop fix: $20 estimated, 1 of 1 read
    write: $20 estimated, 1 started
  total $35
    claude $35 derived
"#,
    );
}
