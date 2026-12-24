---
level: patch
---

- A Retry is no longer refused, and no longer launches again a loop lap it just stopped, when the
  files of the Run's pipeline change on disk while it resets its nodes.
