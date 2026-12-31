---
level: patch
---

- The session cap counts every item of a collection: a node that runs once per item of a list takes
  one slot per item at work, no longer one for them all. A list longer than the free slots now runs
  in turns, and PDO never starts more agents than the cap.
- An item that finds no free slot waits for its own, then starts, in the order of the list. The items
  at work beside it complete as usual: `pdo complete` is no longer refused to them, and the Run no
  longer stops short. The node's iterations menu shows which items wait, and an item that waits shows
  "Waiting for a free session slot" in place of a terminal.
- The death of an item is told at once, even while other items wait for a slot.
