---
level: patch
---

- Reopening a Run whose agent's session died starts the dead nodes again, each at its own lap and
  over its partial files. It used to answer that all was well and start nothing.
- `pdo run reopen --json`, and the resume of a stopped Run over HTTP, name the nodes they start, or
  say why nothing started. On a finished Run, they answered `noop` while a node was starting.
- After a Run is cancelled then reopened, the terminal already open on a node shows its new session
  by itself instead of staying on the last screen of the old one.
- `pdo run reopen --help` says that it also reopens a Run parked by an incident.
