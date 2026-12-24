---
level: patch
---

- Reopening a Run whose agent's session died starts the dead nodes again, each at its own lap and
  over its partial files. It used to answer that all was well and start nothing. `pdo run reopen
  --json` now names what started, or says why nothing did.
