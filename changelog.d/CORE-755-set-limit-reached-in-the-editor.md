---
level: minor
---

- The editor sets where a bounded loop goes when its laps run out, without YAML. In the panel of the
  loop, the menu "Out of laps" says "Wait for me", the default, or "Go to" a node outside the loop or
  End. On the canvas, a round handle on the right side of the loop's frame is pulled to that node. Both
  change the same "limit reached" edge: a new target replaces the former one, "Wait for me" removes it,
  and one Undo takes each change back. A member of the loop is refused. A node that runs on demand,
  that runs before the loop or that always leads back to it is greyed in the menu with the reason.
- Undo and Redo keep the panel of a loop open.
- A loop that holds another one is drawn around its frame: their lap counters no longer overlap.
