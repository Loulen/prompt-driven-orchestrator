---
level: patch
---

- An agent that runs "pdo run cancel" on its own Run no longer leaves it paused: the Run ends
  halted, with the reason "cancelled".
- A node a forced route leads to is no longer skipped as unreachable, in the instant before it
  starts, when the condition of its edge does not hold.
- In a loop, a Retry of a node the last lap skipped no longer runs the node after it twice, once on
  each lap.
