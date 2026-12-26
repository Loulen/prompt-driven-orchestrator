//! The fields at the head of a file: what is shown of them, and what a pipeline asks for.

use pretty_assertions::assert_str_eq;

use super::sheet::follow;
use crate::application::node::outputs::{corrective_message, FieldViolation};

/// The head of a file is shown whatever is in it, in the order of its fields.
#[test]
fn the_head_of_a_file() {
    follow(
        r#"
start -> make
make -> end
> run_started
= make/iter-1/out/output.md ---|words: a b|yes: true|no: null|int: -3|big: 18446744073709551615|half: 0.5|endless: .inf|list: [1, [two]]|map: {b: 1, a: {c: 2}, 3: x}|tag: !note 4|---
? make#1
  in in
    _input/output.md, absent
  out out
    make/iter-1/out/output.md, 154 bytes, @0.5 {"big":1.8446744073709552e+19,"endless":null,"half":0.5,"int":-3,"list":[1,["two"]],"map":{"a":{"c":2},"b":1},"no":null,"tag":4,"words":"a b","yes":true}
  complete
= make/iter-1/out/output.md ---|---
? make#1
  in in
    _input/output.md, absent
  out out
    make/iter-1/out/output.md, 7 bytes, @0.5
  complete
= make/iter-1/out/output.md ---|a: [|---
? make#1
  in in
    _input/output.md, absent
  out out
    make/iter-1/out/output.md, 12 bytes, @0.5
  complete
"#,
    );
}

/// What the pipeline asks for at the head of a file is asked for before the node may complete, and
/// said field by field.
#[test]
fn what_is_asked_of_the_head_of_a_file() {
    follow(
        r#"
start -> judge
judge -> end
node {"id": "judge", "outputs": [{"name": "out", "frontmatter": {"verdict": {"type": "enum", "allowed": ["PASS", "3"]}, "any": {"type": "enum"}, "count": {"type": "int"}, "title": {"type": "string"}, "final": {"type": "bool"}, "issues": {"type": "list"}, "odd": {"type": "date"}}}, {"name": "aside", "frontmatter": {}}, {"name": "page", "port_type": "html", "frontmatter": {"title": {"type": "string"}}}]}
> run_started
= judge/iter-1/aside/output.md 1
= judge/iter-1/page/output.html 1
= judge/iter-1/out/output.md ---|verdict: PASS|any: x|count: 3|title: t|final: true|issues: [a, b]|odd: 1|more: {a: 1}|---
? judge#1
  in in
    _input/output.md, absent
  out out
    judge/iter-1/out/output.md, 93 bytes, @0.5 {"any":"x","count":3,"final":true,"issues":["a","b"],"more":{"a":1},"odd":1,"title":"t","verdict":"PASS"}
  out aside
    judge/iter-1/aside/output.md, 1 bytes, @0.5
  out page (html)
    judge/iter-1/page/output.html, 1 bytes, @0.5
  complete
= judge/iter-1/out/output.md ---|verdict: 3|any: 1.5|count: 18446744073709551615|title: ""|final: false|issues: []|odd: null|---
? judge#1
  in in
    _input/output.md, absent
  out out
    judge/iter-1/out/output.md, 99 bytes, @0.5 {"any":1.5,"count":1.8446744073709552e+19,"final":false,"issues":[],"odd":null,"title":"","verdict":3}
  out aside
    judge/iter-1/aside/output.md, 1 bytes, @0.5
  out page (html)
    judge/iter-1/page/output.html, 1 bytes, @0.5
  complete
= judge/iter-1/out/output.md ---|verdict: MAYBE|any: x|count: 1.5|title: 3|final: "true"|issues: a|odd: x|---
? judge#1
  in in
    _input/output.md, absent
  out out
    judge/iter-1/out/output.md, 80 bytes, @0.5 {"any":"x","count":1.5,"final":"true","issues":"a","odd":"x","title":3,"verdict":"MAYBE"}
  out aside
    judge/iter-1/aside/output.md, 1 bytes, @0.5
  out page (html)
    judge/iter-1/page/output.html, 1 bytes, @0.5
  refused
    out, count: expected int, got '1.5'
    out, final: expected bool, got 'true'
    out, issues: expected list, got 'a'
    out, title: expected string, got '3'
    out, verdict: value 'MAYBE' not in allowed values: ["PASS", "3"]
= judge/iter-1/out/output.md ---|verdict: [PASS]|count: null|title: null|final: null|issues: {a: 1}|---
? judge#1
  in in
    _input/output.md, absent
  out out
    judge/iter-1/out/output.md, 74 bytes, @0.5 {"count":null,"final":null,"issues":{"a":1},"title":null,"verdict":["PASS"]}
  out aside
    judge/iter-1/aside/output.md, 1 bytes, @0.5
  out page (html)
    judge/iter-1/page/output.html, 1 bytes, @0.5
  refused
    out, any: missing required field
    out, count: expected int, got 'null'
    out, final: expected bool, got 'null'
    out, issues: expected list, got 'a: 1'
    out, odd: missing required field
    out, title: expected string, got 'null'
    out, verdict: value '- PASS' not in allowed values: ["PASS", "3"]
= judge/iter-1/out/output.md No head.
? judge#1
  in in
    _input/output.md, absent
  out out
    judge/iter-1/out/output.md, 8 bytes, @0.5
  out aside
    judge/iter-1/aside/output.md, 1 bytes, @0.5
  out page (html)
    judge/iter-1/page/output.html, 1 bytes, @0.5
  refused
    out, any: missing required field
    out, count: missing required field
    out, final: missing required field
    out, issues: missing required field
    out, odd: missing required field
    out, title: missing required field
    out, verdict: missing required field
= judge/iter-1/out/output.md ---|verdict: [PASS|---
? judge#1
  in in
    _input/output.md, absent
  out out
    judge/iter-1/out/output.md, 22 bytes, @0.5
  out aside
    judge/iter-1/aside/output.md, 1 bytes, @0.5
  out page (html)
    judge/iter-1/page/output.html, 1 bytes, @0.5
  refused
    out, any: frontmatter could not be parsed
    out, count: frontmatter could not be parsed
    out, final: frontmatter could not be parsed
    out, issues: frontmatter could not be parsed
    out, odd: frontmatter could not be parsed
    out, title: frontmatter could not be parsed
    out, verdict: frontmatter could not be parsed
"#,
    );
}

/// The one message a node gets before it fails for good.
#[test]
fn what_a_refused_node_is_told() {
    let refused = |port: &str, field: &str, reason: &str| FieldViolation {
        port: port.into(),
        field: field.into(),
        reason: reason.into(),
    };
    assert_str_eq!(
        corrective_message(&[
            refused("review", "verdict", "missing required field"),
            refused("page", "count", "expected int, got 'x'"),
        ]),
        r#"Your output frontmatter does not match the declared schema, so your completion was REFUSED. The node is still running and nothing has failed: it is still your turn. Fix the following:
  - port 'review', field 'verdict': missing required field
  - port 'page', field 'count': expected int, got 'x'
This is your ONE retry (limit: 1 retry, 2 attempts total) — the next mismatch fails the node. After correcting, call pdo complete again. Do NOT call pdo fail."#
    );
}
