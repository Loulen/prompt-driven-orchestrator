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
- A collection behind a loop that ran out of laps now plays its whole list when the loop gets one
  more lap after a Retry beside it. The Run used to end `completed` without the items.
- A loop that leaves for a collection at its last lap, and a route forced into a collection, now
  play the whole list, once the other nodes that feed the collection are over. The first item used
  to start without its item, or alone.
- On a Run, the badge of a collection that never started its items no longer shows a count.
