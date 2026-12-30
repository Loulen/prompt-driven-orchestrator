---
level: minor
---

- A node whose `required` input can no longer arrive is always skipped, with the name of that input
  in the reason, whichever of its other inputs ends first. In a loop this is judged lap by lap: a
  file of an earlier lap no longer counts, the skip is recorded at the lap it happens, no file is
  overwritten, and Retry replays that lap.
- A Run that avoids a loop goes on: the node after the loop starts and the nodes of the loop are
  skipped, instead of waiting for each other forever.
- A Run whose last node at work ends without starting anything waits for its user at once and says
  why, instead of two minutes later. When a skipped node held the only way to the end, the reason
  names that node and its missing input.
- A node fed by conditional edges alone starts as soon as its last undecided branch ends, even when
  that branch is not the one taken. It used to depend on which branch ended last, and could leave
  the Run waiting with nothing at work. The node after a collection that the Run avoids starts too.
- An old `type: loop` node opens only when an edge into it is taken. It used to open as soon as the
  node before it ended, whatever its condition said, and started its body for a branch not taken. When
  another branch starts its body, the loop is entered at lap 1: its next laps, its `break` and what
  follows it work as usual, and nothing after the loop starts before the loop is done.
