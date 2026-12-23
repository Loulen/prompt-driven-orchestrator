---
level: patch
---

- On an instance with a long history, a node starts, hands over to the next one and ends faster: these gestures read
  the live Runs, or the Run and its children, instead of every Run ever launched. The daemon also starts faster: it
  serves before it checks the archived Runs.
- The list of Runs and the disk page answer faster on such an instance.
- One damaged row in the database no longer keeps the daemon from starting: the other Runs stay available.
