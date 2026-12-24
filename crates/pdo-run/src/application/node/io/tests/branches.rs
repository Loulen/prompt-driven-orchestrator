//! What a node reads of the branches that lead to it.

use super::sheet::follow;

/// A branch that ran is no input when its edge did not fire at the lap read, the last one it
/// completed (CORE-651). The same rule as when the node starts, with the variables of the Run.
#[test]
fn what_a_branch_whose_edge_did_not_fire_gives() {
    follow(
        r#"
start -> gen
start -> slow
slow -> both.note
slow -> both.x
gen -> both.draft when {"verdict": {"eq": "$OK"}}
gen -> both.x when {"verdict": {"eq": "$OK"}}
both -> end
set {"variables": {"OK": "pass"}}
> run_started
> node_started slow#1
= slow/iter-1/out/output.md slow
> node_completed slow#1
> node_started gen#1
= gen/iter-1/out/output.md ---|verdict: other|---|
> node_completed gen#1
? both#1
  in note
    slow/iter-1/out/output.md, 4 bytes, @1.5
  in x
    slow/iter-1/out/output.md, 4 bytes, @1.5
  out out, missing
    both/iter-1/out/output.md, absent
  incomplete: out
> node_started gen#2
= gen/iter-2/out/output.md ---|verdict: pass|---|
? both#1
  in note
    slow/iter-1/out/output.md, 4 bytes, @1.5
  in x
    slow/iter-1/out/output.md, 4 bytes, @1.5
  out out, missing
    both/iter-1/out/output.md, absent
  incomplete: out
> node_completed gen#2
? both#1
  in note
    slow/iter-1/out/output.md, 4 bytes, @1.5
  in x, several
    slow/iter-1/out/output.md, 4 bytes, @1.5
    gen/iter-2/out/output.md, 22 bytes, @5.5 {"verdict":"pass"}
  in draft
    gen/iter-2/out/output.md, 22 bytes, @5.5 {"verdict":"pass"}
  out out, missing
    both/iter-1/out/output.md, absent
  incomplete: out
> node_started gen#3
= gen/iter-3/out/output.md ---|verdict: other|---|
? both#1
  in note
    slow/iter-1/out/output.md, 4 bytes, @1.5
  in x, several
    slow/iter-1/out/output.md, 4 bytes, @1.5
    gen/iter-2/out/output.md, 22 bytes, @5.5 {"verdict":"pass"}
  in draft
    gen/iter-2/out/output.md, 22 bytes, @5.5 {"verdict":"pass"}
  out out, missing
    both/iter-1/out/output.md, absent
  incomplete: out
"#,
    );
    // Read later, a lap still shows what fired at that lap: here `b` alone, then `a` alone.
    follow(
        r#"
start -> a
a -> b when {"route": {"eq": "$B"}}
a -> c.from_a else
b -> c.from_b
c -> a.again when {"verdict": {"eq": "FAIL"}}
c -> end when {"verdict": {"eq": "PASS"}}
loop {"id": "lap", "kind": "bounded", "members": ["a", "b", "c"], "max_iter": 3}
set {"variables": {"B": "b"}}
> run_started
> node_started a#1
= a/iter-1/out/output.md ---|route: b|---|
> node_completed a#1
> node_started b#1
= b/iter-1/out/output.md b
> node_completed b#1
> node_started c#1
= c/iter-1/out/output.md ---|verdict: FAIL|---|
> node_completed c#1
> node_started a#2
= a/iter-2/out/output.md ---|route: c|---|
> node_completed a#2
> node_started c#2
= c/iter-2/out/output.md ---|verdict: PASS|---|
> node_completed c#2
? c#1
  in from_b
    b/iter-1/out/output.md, 1 bytes, @3.5
  out out
    c/iter-1/out/output.md, 22 bytes, @5.5 {"verdict":"FAIL"}
  complete
? a#2
  in in
    _input/output.md, absent
  in again
    c/iter-1/out/output.md, 22 bytes, @5.5 {"verdict":"FAIL"}
  out out
    a/iter-2/out/output.md, 17 bytes, @7.5 {"route":"c"}
  complete
? c#2
  in from_a
    a/iter-2/out/output.md, 17 bytes, @7.5 {"route":"c"}
  out out
    c/iter-2/out/output.md, 22 bytes, @9.5 {"verdict":"PASS"}
  complete
"#,
    );
}
