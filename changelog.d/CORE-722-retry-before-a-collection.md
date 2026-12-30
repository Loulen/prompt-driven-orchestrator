---
level: patch
---

- A Retry of a node placed before a collection now plays the whole new list, items 1 to N, then
  what follows. The Run used to end `completed` without the work, or to stay stuck until it read
  as stalled. An item still at work is stopped first, and the results of the items before are
  cleared.
- A node fed by a collection and by another branch no longer waits forever when the Run does not
  take the branch to the collection.
