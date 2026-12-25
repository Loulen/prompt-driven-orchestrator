---
level: patch
---

- An agent that runs `pdo node done` on its own node no longer leaves the Run stuck: its session
  ends and the next nodes start.
- The panel of an edge, and the path of the chat mode, no longer say "fired" or "taken" for the edge
  going back in a loop when the review passed: they used to, because its target had already run.
