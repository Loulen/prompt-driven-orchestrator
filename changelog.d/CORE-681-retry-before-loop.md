---
level: patch
---

- A Retry on a node placed before a bounded loop no longer leaves the Run "running" for good: the loop goes on at its next lap and gets its declared number of laps again (at most 3: a Retry during lap 2 goes on at lap 3 of 5, a second one during lap 3 at lap 4 of 6), a loop ended by hand opens again, a lap still at work is stopped, and the files of the laps already played are kept. The loop's corner and inspector read the raised bound (`3/5`, not `3/3`).
- Stopping a `script` node now stops its script: it no longer runs on until its timeout and writes into the Run's worktree after the Stop.
