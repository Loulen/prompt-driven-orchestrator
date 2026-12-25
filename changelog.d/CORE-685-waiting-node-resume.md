---
level: patch
---

- A node that waited for a session slot when its Run was paused or cancelled starts on Resume or
  Reopen as soon as a slot is free, instead of waiting for a node to end elsewhere. At a full cap,
  the answer to Resume and Reopen says that the node still waits for the cap. The other commands
  that bring a stopped Run back (an injected artifact, a forced route, a raised loop limit) start
  its waiting nodes too.
