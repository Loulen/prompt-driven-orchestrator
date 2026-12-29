---
level: minor
api: minor
---

- Extensions (contract 1.8): a provider of Runners can refuse a sandboxed Run too, with
  `AssignmentRefusal::for_sandboxed_too()`. The Run is not created and its creation says why, with
  the remedy. Without it, the refusal of a sandboxed Run is still ignored.
