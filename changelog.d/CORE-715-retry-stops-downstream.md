---
level: patch
---

- A Retry now stops the agents of the nodes after the retried one that are still at work or waiting
  for someone, each lap of a collection included. They used to go on in the Run's worktree, shown
  nowhere, beside the node that was starting again.
