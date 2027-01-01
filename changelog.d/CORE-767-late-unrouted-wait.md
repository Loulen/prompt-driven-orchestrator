---
level: patch
---

- A Run no longer stays "Awaiting you" for good when two nodes of a loop finish at the same moment
  and only one of them asks for another lap: the loop goes on, a node after it is no longer
  skipped, and the Run completes. A Run with no path left to End still waits, with the same reason.
- When the cost cap of a loop refuses its next lap and another node is retried, the Run goes back to
  "budget reached" once that node is done: it no longer completes over the refused lap.
