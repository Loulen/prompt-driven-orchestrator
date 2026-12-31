---
level: patch
---

- A node stopped by a person stays stopped when the bounds of a loop change (`pdo run region --max`,
  `--bump`, `--max-cost` and `--end`, "Add laps...", the laps changed in "Edit for this run"): the
  laps given are played, then the Run waits on "blocked behind: ..." that node until a Retry or a
  Start. It no longer starts again by itself, nor does the Run read "running" for two minutes with
  nothing at work.
- A loop out of laps, or closed by hand, while one of its nodes is stopped names that node in the
  reason of the Run.
- One of these commands on a cancelled Run starts again at once the nodes the cancel stopped.
- A command on the routing (`region`, `force-route`, `resume`) that starts nothing in a Run already
  waiting for its user answers with what the Run waits for, no longer "no eligible spawn".
  When a node only asks its user a question, the answer quotes that question and calls it no
  incident.
- With a failed node and nothing else to run, a command on the routing (`resume` and `reopen`
  included), or the end of the last node at work, has the Run wait at once on "blocked behind: ..."
  that node. It read "running" for up to half a minute, with nothing at work.
