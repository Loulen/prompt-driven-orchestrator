---
level: patch
---

- A Retry on a node placed before a bounded loop no longer leaves the Run "running" for good: the loop goes on at its next lap, with as many laps as it was allowed before (at most 3: a Retry during lap 2 goes on at lap 3 of 5, a second one during lap 3 at lap 4 of 6; a maximum changed by hand counts), a loop ended by hand opens again, a lap still at work is stopped, and the files of the laps already played are kept. The loop's corner and inspector read the raised bound (`3/5`, not `3/3`).
- "Edit for this run" is no longer refused because a loop went past its declared number of laps, unless the edit changes that number; a number changed there counts for the laps under way, also after a Retry or `pdo run region --max`.
- Stopping a `script` node now stops its script: it no longer runs on until its timeout and writes into the Run's worktree after the Stop.
