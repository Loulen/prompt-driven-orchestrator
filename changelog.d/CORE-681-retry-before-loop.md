---
level: patch
---

- A Retry on a node placed before a bounded loop no longer leaves the Run "running" for good: the loop goes on at its next lap with its number of laps added again (lap 3 of 5 after a Retry during lap 2 of 3), a lap still at work is stopped, and the files of the laps already played are kept. The loop's corner and inspector read the raised bound (`3/5`, not `3/3`).
- Stopping a `script` node now stops its script: it no longer runs on until its timeout and writes into the Run's worktree after the Stop.
