---
level: patch
---

- Marking a node done is refused for its true reason once its Run is cancelled or parked: a stopped
  node reads "is Stopped: cannot complete", an interrupted one "is Interrupted: cannot complete",
  instead of "was never started". The node panel shows that refusal when the node stops while its
  Approve is on its way, no longer says that the node is now failed, and forgets the refusal once the
  node runs again.
- The Chat view says why an Approve was refused, under its head. It said nothing before.
