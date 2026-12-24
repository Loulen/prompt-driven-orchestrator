//! What a node was given and what it wrote, told as sheets (`sheet.rs` says how to read one): the
//! node's panel, and the answer to `pdo complete`, read the same files.

mod dates;
mod heads;
mod live;
mod sheet;

use sheet::follow;

/// Two sources under one name make a list. A source whose branch was not taken gives nothing, one
/// that did nothing yet gives the file it will write, and a source of files gives all those of its
/// folder.
#[test]
fn what_a_node_was_given() {
    follow(
        r#"
start -> one
start -> two
start -> away
start -> late
one -> sum.notes
two -> sum.notes
away -> sum.notes
two -> sum.plan
one.dump -> sum.dump
two -> sum.laps repeated
late -> sum.other
sum -> end
node {"id": "one", "outputs": [{"name": "out"}, {"name": "dump", "port_type": "files"}]}
> run_started
= one/iter-1/out/output.md From one.
> node_started two#1
= two/iter-1/out/output.md ---|verdict: PASS|---|From two.
> node_completed two#1
> node_completed away#1 {"skipped": true, "source": "auto_skip_unreachable"}
= one/iter-1/dump/b.csv 1
= one/iter-1/dump/a.pdf 12
? sum#1
  in notes, several
    one/iter-1/out/output.md, 9 bytes, @0.5
    two/iter-1/out/output.md, 31 bytes, @1.5 {"verdict":"PASS"}
  in plan
    two/iter-1/out/output.md, 31 bytes, @1.5 {"verdict":"PASS"}
  in dump (files)
    one/iter-1/dump/a.pdf, 2 bytes, @3.5
    one/iter-1/dump/b.csv, 1 bytes, @3.5
  in laps, several
    two/iter-1/out/output.md, 31 bytes, @1.5 {"verdict":"PASS"}
  in other
    late/iter-1/out/output.md, absent
  out out, missing
    sum/iter-1/out/output.md, absent
  incomplete: out
? nobody#1
  complete
"#,
    );
    // Of a source that did several laps, the last one it completed, or all of those.
    follow(
        r#"
start -> one
one -> sum.last
one -> sum.laps repeated
sum -> end
> run_started
> node_started one#1
= one/iter-1/out/output.md 1
> node_completed one#1
> node_started one#2
= one/iter-2/out/output.md 1
> node_failed one#2
> node_started one#3
= one/iter-3/out/output.md 1
> node_completed one#3
> node_started one#4
= one/iter-4/out/output.md 1
> node_failed one#4
? sum#5
  in last
    one/iter-3/out/output.md, 1 bytes, @5.5
  in laps, several
    one/iter-1/out/output.md, 1 bytes, @1.5
    one/iter-3/out/output.md, 1 bytes, @5.5
  out out, missing
    sum/iter-5/out/output.md, absent
  incomplete: out
"#,
    );
}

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

/// The nodes after the start read the prompt of the Run and the files given with it. Its images are
/// shown elsewhere.
#[test]
fn what_the_run_was_given() {
    follow(
        r#"
start -> plan
plan -> end
node {"id": "alone", "inputs": [{"name": "task"}]}
node {"id": "deaf", "inputs": [{"name": "brief"}]}
> run_started
? plan#1
  in in
    _input/output.md, absent
  out out, missing
    plan/iter-1/out/output.md, absent
  incomplete: out
? alone#1
  in task
    _input/output.md, absent
  complete
= _input/output.md Do it.
= _input/spec.md 1
= _input/data.json {}
= _input/photo.PNG 1
? plan#1
  in in
    _input/output.md, 6 bytes, @0.5
    _input/data.json, 2 bytes, @0.5
    _input/spec.md, 1 bytes, @0.5
  out out, missing
    plan/iter-1/out/output.md, absent
  incomplete: out
? alone#1
  in task
    _input/output.md, 6 bytes, @0.5
    _input/data.json, 2 bytes, @0.5
    _input/spec.md, 1 bytes, @0.5
  complete
? deaf#1
  complete
"#,
    );
}

/// Each kind of output has its file, or its folder and what may be in it.
#[test]
fn what_a_node_wrote() {
    follow(
        r#"
start -> make
make -> end
node {"id": "make", "outputs": [{"name": "out"}, {"name": "page", "port_type": "html"}, {"name": "cover", "port_type": "image"}, {"name": "shots", "port_type": "image_list"}, {"name": "data", "port_type": "files"}]}
> run_started
? make#2
  in in
    _input/output.md, absent
  out out, missing
    make/iter-2/out/output.md, absent
  out page (html), missing
    make/iter-2/page/output.html, absent
  out cover (image), missing
  out shots (image_list), missing
  out data (files), missing
  incomplete: out, page, cover, shots, data
= make/iter-1/out/output.md The lap before.
= make/iter-2/out/notes.md 1
= make/iter-2/page/output.md 1
= make/iter-2/cover/notes.txt 1
= make/iter-2/shots/a.png/
= make/iter-2/data/old/
? make#2
  in in
    _input/output.md, absent
  out out, missing
    make/iter-2/out/output.md, absent
  out page (html), missing
    make/iter-2/page/output.html, absent
  out cover (image), missing
  out shots (image_list), missing
  out data (files), missing
  incomplete: out, page, cover, shots, data
= make/iter-2/out/output.md ---|verdict: PASS|---|Done.
= make/iter-2/page/output.html ---|verdict: PASS|---|<p>
= make/iter-2/cover/a.webp 1
= make/iter-2/shots/d.gif 1
= make/iter-2/shots/c.JPEG 1
= make/iter-2/shots/b.jpg 1
= make/iter-2/data/b 1
= make/iter-2/data/a.csv 1
? make#2
  in in
    _input/output.md, absent
  out out
    make/iter-2/out/output.md, 27 bytes, @0.5 {"verdict":"PASS"}
  out page (html)
    make/iter-2/page/output.html, 25 bytes, @0.5
  out cover (image)
    make/iter-2/cover/a.webp, 1 bytes, @0.5
  out shots (image_list)
    make/iter-2/shots/b.jpg, 1 bytes, @0.5
    make/iter-2/shots/c.JPEG, 1 bytes, @0.5
    make/iter-2/shots/d.gif, 1 bytes, @0.5
  out data (files)
    make/iter-2/data/a.csv, 1 bytes, @0.5
    make/iter-2/data/b, 1 bytes, @0.5
  complete
= make/iter-2/cover/b.png 1
? make#2
  in in
    _input/output.md, absent
  out out
    make/iter-2/out/output.md, 27 bytes, @0.5 {"verdict":"PASS"}
  out page (html)
    make/iter-2/page/output.html, 25 bytes, @0.5
  out cover (image)
    make/iter-2/cover/a.webp, 1 bytes, @0.5
    make/iter-2/cover/b.png, 1 bytes, @0.5
  out shots (image_list)
    make/iter-2/shots/b.jpg, 1 bytes, @0.5
    make/iter-2/shots/c.JPEG, 1 bytes, @0.5
    make/iter-2/shots/d.gif, 1 bytes, @0.5
  out data (files)
    make/iter-2/data/a.csv, 1 bytes, @0.5
    make/iter-2/data/b, 1 bytes, @0.5
  refused
    cover, (image): image port expects exactly 1 image file, found 2
"#,
    );
}

/// A file too large to come back from the Runner that wrote it leaves a note in its place. The note
/// counts as the file, except for what has to be read in it.
#[test]
fn a_file_that_stayed_on_its_runner() {
    follow(
        r#"
start -> make
make -> end
node {"id": "make", "outputs": [{"name": "out", "frontmatter": {}}, {"name": "page", "port_type": "html"}, {"name": "cover", "port_type": "image"}, {"name": "shots", "port_type": "image_list"}, {"name": "data", "port_type": "files"}]}
> run_started
= make/iter-1/out/output.md.not-shipped.md 1
= make/iter-1/out/b.mp4.not-shipped.md 1
= make/iter-1/out/a.mp4.not-shipped.md 1
= make/iter-1/out/c.mp4 1
= make/iter-1/page/output.html.not-shipped.md 1
= make/iter-1/cover/a.bin.not-shipped.md 1
= make/iter-1/shots/a.png.not-shipped.md 1
= make/iter-1/data/a.csv.not-shipped.md 1
? make#1
  in in
    _input/output.md, absent
  out out
    make/iter-1/out/output.md.not-shipped.md, 1 bytes, @0.5
    make/iter-1/out/a.mp4.not-shipped.md, 1 bytes, @0.5
    make/iter-1/out/b.mp4.not-shipped.md, 1 bytes, @0.5
  out page (html)
    make/iter-1/page/output.html.not-shipped.md, 1 bytes, @0.5
  out cover (image), missing
  out shots (image_list)
    make/iter-1/shots/a.png.not-shipped.md, 1 bytes, @0.5
  out data (files)
    make/iter-1/data/a.csv.not-shipped.md, 1 bytes, @0.5
  incomplete: cover
= make/iter-1/cover/a.gif.not-shipped.md 1
? make#1
  in in
    _input/output.md, absent
  out out
    make/iter-1/out/output.md.not-shipped.md, 1 bytes, @0.5
    make/iter-1/out/a.mp4.not-shipped.md, 1 bytes, @0.5
    make/iter-1/out/b.mp4.not-shipped.md, 1 bytes, @0.5
  out page (html)
    make/iter-1/page/output.html.not-shipped.md, 1 bytes, @0.5
  out cover (image)
    make/iter-1/cover/a.gif.not-shipped.md, 1 bytes, @0.5
  out shots (image_list)
    make/iter-1/shots/a.png.not-shipped.md, 1 bytes, @0.5
  out data (files)
    make/iter-1/data/a.csv.not-shipped.md, 1 bytes, @0.5
  complete
= make/iter-1/out/output.md 1
= make/iter-1/cover/a.gif 1
= make/iter-1/shots/a.png 1
? make#1
  in in
    _input/output.md, absent
  out out
    make/iter-1/out/output.md, 1 bytes, @0.5
    make/iter-1/out/a.mp4.not-shipped.md, 1 bytes, @0.5
    make/iter-1/out/b.mp4.not-shipped.md, 1 bytes, @0.5
  out page (html)
    make/iter-1/page/output.html.not-shipped.md, 1 bytes, @0.5
  out cover (image)
    make/iter-1/cover/a.gif, 1 bytes, @0.5
  out shots (image_list)
    make/iter-1/shots/a.png, 1 bytes, @0.5
  out data (files)
    make/iter-1/data/a.csv.not-shipped.md, 1 bytes, @0.5
  complete
= make/iter-1/cover/b.gif.not-shipped.md 1
? make#1
  in in
    _input/output.md, absent
  out out
    make/iter-1/out/output.md, 1 bytes, @0.5
    make/iter-1/out/a.mp4.not-shipped.md, 1 bytes, @0.5
    make/iter-1/out/b.mp4.not-shipped.md, 1 bytes, @0.5
  out page (html)
    make/iter-1/page/output.html.not-shipped.md, 1 bytes, @0.5
  out cover (image)
    make/iter-1/cover/a.gif, 1 bytes, @0.5
    make/iter-1/cover/b.gif.not-shipped.md, 1 bytes, @0.5
  out shots (image_list)
    make/iter-1/shots/a.png, 1 bytes, @0.5
  out data (files)
    make/iter-1/data/a.csv.not-shipped.md, 1 bytes, @0.5
  refused
    cover, (image): image port expects exactly 1 image file, found 2 (1 of them too large to ship, kept on the Runner: see its `.not-shipped.md` note)
"#,
    );
    follow(
        r#"
start -> judge
judge -> end
node {"id": "judge", "outputs": [{"name": "out", "frontmatter": {"verdict": {"type": "string"}}}]}
> run_started
= judge/iter-1/out/output.md.not-shipped.md 1
? judge#1
  in in
    _input/output.md, absent
  out out
    judge/iter-1/out/output.md.not-shipped.md, 1 bytes, @0.5
  refused
    out, (frontmatter): output.md is over the 8 MiB a provided Runner ships and stayed there: its frontmatter cannot be read, write it under 8 MiB
"#,
    );
}

/// What the panel is sent of a file: « inherited » and a date only when there is something to say.
#[test]
fn what_the_panel_is_sent_of_a_file() {
    let absent = super::FileInfo {
        path: "plan/iter-1/out/output.md".into(),
        exists: false,
        size: None,
        frontmatter: None,
        inherited: false,
        modified_at: None,
    };
    let old = super::FileInfo {
        exists: true,
        size: Some(4),
        inherited: true,
        modified_at: Some("2026-01-01T00:00:30.000Z".into()),
        ..absent.clone()
    };
    let sent = serde_json::to_string_pretty(&[absent, old]).unwrap();
    pretty_assertions::assert_str_eq!(
        sent,
        r#"[
  {
    "path": "plan/iter-1/out/output.md",
    "exists": false,
    "size": null,
    "frontmatter": null
  },
  {
    "path": "plan/iter-1/out/output.md",
    "exists": true,
    "size": 4,
    "frontmatter": null,
    "inherited": true,
    "modified_at": "2026-01-01T00:00:30.000Z"
  }
]"#
    );
}
