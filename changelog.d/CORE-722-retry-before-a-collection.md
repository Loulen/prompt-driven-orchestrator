---
level: patch
---

- A Retry of a node placed before a collection now plays the whole new list, items 1 to N, then
  what follows. The Run used to end `completed` without the work, or to stay stuck until it read
  as stalled. An item still at work is stopped first, and the results of the items before are
  cleared.
- A node fed by a collection and by another branch no longer waits forever when the Run does not
  take the branch to the collection.
- A collection fed by several nodes now waits for all of them, then plays the list of the one that
  carries it. It used to start on the first node to complete, and to play nothing when that one had
  no list.
- On a Run, the badge of a collection that never started its items no longer shows a count.
