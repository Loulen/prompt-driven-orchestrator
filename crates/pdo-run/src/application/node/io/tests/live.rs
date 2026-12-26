//! What a node shows while it works.

use super::sheet::follow;

/// The pipeline says what the node will show, there or not yet. Whatever else it puts in its folder is
/// shown after, and none of it is ever asked for.
#[test]
fn what_a_node_shows_while_it_works() {
    follow(
        r#"
start -> draw
draw -> end
node {"id": "draw", "live_artifacts": [{"name": "page", "port_type": "html", "frontmatter": {"title": {"type": "string"}}}, {"name": "cover", "port_type": "image"}, {"name": "shots", "port_type": "image_list"}, {"name": "data", "port_type": "files"}, {"name": "plain", "frontmatter": {}}]}
> run_started
? draw#1
  in in
    _input/output.md, absent
  out out, missing
    draw/iter-1/out/output.md, absent
  live page (html), declared: draw/iter-1/live/page.html
  live cover (image), declared: draw/iter-1/live/cover/
  live shots (image_list), declared: draw/iter-1/live/shots/
  live data (files), declared: draw/iter-1/live/data/
  live plain, declared: draw/iter-1/live/plain.md
  incomplete: out
> node_started draw#1
= draw/iter-1/live/page.html ---|a: 1|---
= draw/iter-1/live/cover/a.png 1
= draw/iter-1/live/shots/b.png 1
= draw/iter-1/live/shots/a.png @0.5 1
= draw/iter-1/live/shots/notes.txt 1
= draw/iter-1/live/data/b.csv 1
= draw/iter-1/live/data/a.pdf 1
= draw/iter-1/live/data/.a.pdf.swp 1
= draw/iter-1/live/plain.md ---|a: 1|---
= draw/iter-1/live/also.md 1
? draw#1
  in in
    _input/output.md, absent
  out out, missing
    draw/iter-1/out/output.md, absent
  live page (html), declared: draw/iter-1/live/page.html, 2026-01-01T00:01:30+00:00
    draw/iter-1/live/page.html, 12 bytes, @1.5
  live cover (image), declared: draw/iter-1/live/cover/, 2026-01-01T00:01:30+00:00
    draw/iter-1/live/cover/a.png, 1 bytes, @1.5
  live shots (image_list), declared: draw/iter-1/live/shots/, 2026-01-01T00:01:30+00:00
    draw/iter-1/live/shots/a.png, 1 bytes, @0.5, inherited
    draw/iter-1/live/shots/b.png, 1 bytes, @1.5
  live data (files), declared: draw/iter-1/live/data/, 2026-01-01T00:01:30+00:00
    draw/iter-1/live/data/a.pdf, 1 bytes, @1.5
    draw/iter-1/live/data/b.csv, 1 bytes, @1.5
  live plain, declared: draw/iter-1/live/plain.md, 2026-01-01T00:01:30+00:00
    draw/iter-1/live/plain.md, 12 bytes, @1.5 {"a":1}
  live also: draw/iter-1/live/also.md, 2026-01-01T00:01:30+00:00
    draw/iter-1/live/also.md, 1 bytes, @1.5
  incomplete: out
? draw#2
  in in
    _input/output.md, absent
  out out, missing
    draw/iter-2/out/output.md, absent
  live page (html), declared: draw/iter-2/live/page.html
  live cover (image), declared: draw/iter-2/live/cover/
  live shots (image_list), declared: draw/iter-2/live/shots/
  live data (files), declared: draw/iter-2/live/data/
  live plain, declared: draw/iter-2/live/plain.md
  incomplete: out
"#,
    );
}

/// What the pipeline says of the head of a file is checked while the node works, and only shown.
#[test]
fn the_head_of_what_a_node_shows() {
    follow(
        r#"
start -> draw
draw -> end
node {"id": "draw", "live_artifacts": [{"name": "progress", "frontmatter": {"step": {"type": "int"}, "status": {"type": "enum", "allowed": ["drafting", "ready"]}}}]}
> run_started
> node_started draw#1
= draw/iter-1/live/progress.md ---|status: drafting|step: two|owner: ana|---
? draw#1
  in in
    _input/output.md, absent
  out out, missing
    draw/iter-1/out/output.md, absent
  live progress, declared: draw/iter-1/live/progress.md, 2026-01-01T00:01:30+00:00
    draw/iter-1/live/progress.md, 45 bytes, @1.5 {"owner":"ana","status":"drafting","step":"two"}
    step: expected int, got 'two'
  incomplete: out
= draw/iter-1/live/progress.md ---|status: ready|step: 3|---
? draw#1
  in in
    _input/output.md, absent
  out out, missing
    draw/iter-1/out/output.md, absent
  live progress, declared: draw/iter-1/live/progress.md, 2026-01-01T00:01:30+00:00
    draw/iter-1/live/progress.md, 29 bytes, @1.5 {"status":"ready","step":3}
  incomplete: out
= draw/iter-1/live/progress.md ---|status: [|---
= draw/iter-1/out/output.md Done.
? draw#1
  in in
    _input/output.md, absent
  out out
    draw/iter-1/out/output.md, 5 bytes, @1.5
  live progress, declared: draw/iter-1/live/progress.md, 2026-01-01T00:01:30+00:00
    draw/iter-1/live/progress.md, 17 bytes, @1.5
    (frontmatter): frontmatter could not be parsed
  complete
"#,
    );
}

/// What it did not say it would show is guessed from the names of the files.
#[test]
fn what_a_node_shows_without_saying_so() {
    follow(
        r#"
start -> draw
draw -> end
> run_started
= draw/iter-1/live/notes.md ---|a: 1|---
= draw/iter-1/live/page.HTM ---|a: 1|---
= draw/iter-1/live/other.html 1
= draw/iter-1/live/shot.png 1
= draw/iter-1/live/raw.csv 1
= draw/iter-1/live/README 1
= draw/iter-1/live/.notes.md.swp 1
= draw/iter-1/live/notes.md.tmp 1
= draw/iter-1/live/notes.md~ 1
= draw/iter-1/live/empty/
= draw/iter-1/live/shots/b.png 1
= draw/iter-1/live/shots/a.gif 1
= draw/iter-1/live/shots/.a.gif 1
= draw/iter-1/live/shots/old/a.txt 1
= draw/iter-1/live/mixed/b.md 1
= draw/iter-1/live/mixed/a.png 1
= draw/iter-1/live/mixed/a.tmp 1
? draw#1
  in in
    _input/output.md, absent
  out out, missing
    draw/iter-1/out/output.md, absent
  live README: draw/iter-1/live/README, 2026-01-01T00:00:30+00:00
    draw/iter-1/live/README, 1 bytes, @0.5
  live empty (image_list): draw/iter-1/live/empty/
  live mixed (files): draw/iter-1/live/mixed/, 2026-01-01T00:00:30+00:00
    draw/iter-1/live/mixed/a.png, 1 bytes, @0.5
    draw/iter-1/live/mixed/b.md, 1 bytes, @0.5
  live notes: draw/iter-1/live/notes.md, 2026-01-01T00:00:30+00:00
    draw/iter-1/live/notes.md, 12 bytes, @0.5 {"a":1}
  live other (html): draw/iter-1/live/other.html, 2026-01-01T00:00:30+00:00
    draw/iter-1/live/other.html, 1 bytes, @0.5
  live page (html): draw/iter-1/live/page.HTM, 2026-01-01T00:00:30+00:00
    draw/iter-1/live/page.HTM, 12 bytes, @0.5
  live raw: draw/iter-1/live/raw.csv, 2026-01-01T00:00:30+00:00
    draw/iter-1/live/raw.csv, 1 bytes, @0.5
  live shot (image): draw/iter-1/live/shot.png, 2026-01-01T00:00:30+00:00
    draw/iter-1/live/shot.png, 1 bytes, @0.5
  live shots (image_list): draw/iter-1/live/shots/, 2026-01-01T00:00:30+00:00
    draw/iter-1/live/shots/a.gif, 1 bytes, @0.5
    draw/iter-1/live/shots/b.png, 1 bytes, @0.5
  incomplete: out
"#,
    );
}
