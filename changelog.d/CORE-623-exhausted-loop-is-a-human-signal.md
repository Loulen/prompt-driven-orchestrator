---
level: patch
---

- The Pipeline Assistant no longer wires an exhaustion edge on a bounded loop: a loop that reaches its max_iter parks the run awaiting you, to raise the cap or cancel the run.
