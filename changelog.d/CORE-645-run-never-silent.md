---
level: patch
---

- A Run with nothing at work and nothing left to start no longer stays "running" for ever. If it had
  reached `End` (the daemon stopped just before it could write it), it is completed when the daemon
  starts again. Otherwise it waits for you after about two minutes, and its reason says what it waits
  for: a node that starts on demand only, a loop that nothing drives on, a node held by an edge back
  without condition, or a node `End` still waits for. Runs already stuck are sorted out the same way at
  the first start of this version, so several of them may ask for you at once.
- A node whose harness PDO does not know (a custom one that was removed, for instance) is interrupted at
  once, with "Unknown harness" and its name on its banner (`harness_unknown`), instead of leaving its Run
  silent.
