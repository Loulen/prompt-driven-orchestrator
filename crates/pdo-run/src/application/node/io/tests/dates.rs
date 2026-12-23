//! When a file was written, and by whom.

use super::sheet::follow;

/// A file that was there before the node started, or before the Run when it did not start yet, is
/// shown as the one of an older session: by its date, or because it came with the branch.
#[test]
fn a_file_older_than_its_node() {
    follow(
        r#"
start -> make
make -> end
node {"id": "make", "outputs": [{"name": "out"}, {"name": "page", "port_type": "html"}, {"name": "shots", "port_type": "image_list"}, {"name": "data", "port_type": "files"}, {"name": "never"}]}
> run_started
= make/iter-1/out/output.md ---|verdict: PASS|---
= make/iter-1/page/output.html 1
= make/iter-1/shots/a.png 1
= make/iter-1/shots/b.png @-0.5 1
= make/iter-1/data/a 1
= make/iter-1/live/a.md 1
? make#1
  in in
    _input/output.md, absent
  out out
    make/iter-1/out/output.md, 21 bytes, @0.5 {"verdict":"PASS"}
  out page (html)
    make/iter-1/page/output.html, 1 bytes, @0.5
  out shots (image_list)
    make/iter-1/shots/a.png, 1 bytes, @0.5
    make/iter-1/shots/b.png, 1 bytes, @-0.5, inherited
  out data (files)
    make/iter-1/data/a, 1 bytes, @0.5
  out never, missing
    make/iter-1/never/output.md, absent
  live a: make/iter-1/live/a.md, 2026-01-01T00:00:30+00:00
    make/iter-1/live/a.md, 1 bytes, @0.5
  incomplete: never
> node_started make#1
= make/iter-1/shots/c.png @1 1
= make/iter-1/data/b 1
= make/iter-1/live/b.md 1
? make#1
  in in
    _input/output.md, absent
  out out
    make/iter-1/out/output.md, 21 bytes, @0.5, inherited {"verdict":"PASS"}
  out page (html)
    make/iter-1/page/output.html, 1 bytes, @0.5, inherited
  out shots (image_list)
    make/iter-1/shots/a.png, 1 bytes, @0.5, inherited
    make/iter-1/shots/b.png, 1 bytes, @-0.5, inherited
    make/iter-1/shots/c.png, 1 bytes, @1
  out data (files)
    make/iter-1/data/a, 1 bytes, @0.5, inherited
    make/iter-1/data/b, 1 bytes, @1.5
  out never, missing
    make/iter-1/never/output.md, absent
  live a: make/iter-1/live/a.md, 2026-01-01T00:00:30+00:00
    make/iter-1/live/a.md, 1 bytes, @0.5, inherited
  live b: make/iter-1/live/b.md, 2026-01-01T00:01:30+00:00
    make/iter-1/live/b.md, 1 bytes, @1.5
  incomplete: never
> node_started make#1
? make#1
  in in
    _input/output.md, absent
  out out
    make/iter-1/out/output.md, 21 bytes, @0.5, inherited {"verdict":"PASS"}
  out page (html)
    make/iter-1/page/output.html, 1 bytes, @0.5, inherited
  out shots (image_list)
    make/iter-1/shots/a.png, 1 bytes, @0.5, inherited
    make/iter-1/shots/b.png, 1 bytes, @-0.5, inherited
    make/iter-1/shots/c.png, 1 bytes, @1, inherited
  out data (files)
    make/iter-1/data/a, 1 bytes, @0.5, inherited
    make/iter-1/data/b, 1 bytes, @1.5, inherited
  out never, missing
    make/iter-1/never/output.md, absent
  live a: make/iter-1/live/a.md, 2026-01-01T00:00:30+00:00
    make/iter-1/live/a.md, 1 bytes, @0.5, inherited
  live b: make/iter-1/live/b.md, 2026-01-01T00:01:30+00:00
    make/iter-1/live/b.md, 1 bytes, @1.5, inherited
  incomplete: never
"#,
    );
    follow(
        r#"
start -> make
make -> end
node {"id": "make", "outputs": [{"name": "out"}, {"name": "page", "port_type": "html"}, {"name": "shots", "port_type": "image_list"}, {"name": "data", "port_type": "files"}, {"name": "never"}]}
> run_started
> node_started make#1
= make/iter-1/out/output.md ---|verdict: PASS|---
= make/iter-1/page/output.html 1
= make/iter-1/shots/a.png 1
= make/iter-1/shots/b.png 1
= make/iter-1/live/a.md 1
= make/iter-10/out/output.md 1
^
= make/iter-1/data/a 1
= make/iter-1/shots/b.png 12
= make/iter-1/live/b.md 1
- make/iter-1/page/output.html
? make#1
  in in
    _input/output.md, absent
  out out
    make/iter-1/out/output.md, 21 bytes, @1.5, inherited {"verdict":"PASS"}
  out page (html), missing
    make/iter-1/page/output.html, absent
  out shots (image_list)
    make/iter-1/shots/a.png, 1 bytes, @1.5, inherited
    make/iter-1/shots/b.png, 2 bytes, @1.5
  out data (files)
    make/iter-1/data/a, 1 bytes, @1.5
  out never, missing
    make/iter-1/never/output.md, absent
  live a: make/iter-1/live/a.md, 2026-01-01T00:01:30+00:00
    make/iter-1/live/a.md, 1 bytes, @1.5, inherited
  live b: make/iter-1/live/b.md, 2026-01-01T00:01:30+00:00
    make/iter-1/live/b.md, 1 bytes, @1.5
  incomplete: page, never
"#,
    );
}

/// The date of a file is given to the millisecond. A file cannot be younger than the end of its lap: a
/// later date is the one of a copy.
#[test]
fn when_a_file_was_written() {
    follow(
        r#"
start -> make
make -> end
node {"id": "make", "outputs": [{"name": "out"}, {"name": "page", "port_type": "html"}, {"name": "data", "port_type": "files"}]}
> run_started
> node_started make#1
= make/iter-1/out/output.md 1
= make/iter-1/page/output.html @7 1
= make/iter-1/data/a 1
= make/iter-1/data/b @2 1
= make/iter-1/data/c @7 1
= make/iter-1/data/d @1.501 1
= make/iter-1/live/a.md @7 1
? make#1
  in in
    _input/output.md, absent
  out out
    make/iter-1/out/output.md, 1 bytes, @1.5
  out page (html)
    make/iter-1/page/output.html, 1 bytes, @7
  out data (files)
    make/iter-1/data/a, 1 bytes, @1.5
    make/iter-1/data/b, 1 bytes, @2
    make/iter-1/data/c, 1 bytes, @7
    make/iter-1/data/d, 1 bytes, 2026-01-01T00:01:30.060Z
  live a: make/iter-1/live/a.md, 2026-01-01T00:07:00+00:00
    make/iter-1/live/a.md, 1 bytes, @7
  complete
> node_completed make#1
> node_started make#2
= make/iter-2/out/output.md @7 1
? make#1
  in in
    _input/output.md, absent
  out out
    make/iter-1/out/output.md, 1 bytes, @1.5
  out page (html)
    make/iter-1/page/output.html, 1 bytes, @2
  out data (files)
    make/iter-1/data/a, 1 bytes, @1.5
    make/iter-1/data/b, 1 bytes, @2
    make/iter-1/data/c, 1 bytes, @2
    make/iter-1/data/d, 1 bytes, 2026-01-01T00:01:30.060Z
  live a: make/iter-1/live/a.md, 2026-01-01T00:07:00+00:00
    make/iter-1/live/a.md, 1 bytes, @7
  complete
? make#2
  in in
    _input/output.md, absent
  out out
    make/iter-2/out/output.md, 1 bytes, @7
  out page (html), missing
    make/iter-2/page/output.html, absent
  out data (files), missing
  incomplete: page, data
"#,
    );
}
