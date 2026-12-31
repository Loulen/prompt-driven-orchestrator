---
level: patch
---

- A question asked by one item of a collection is now told whichever item asks. The node and its Run
  wait for you until it is answered, while the other items go on. The banner names the item
  ("Item 1 asks") and says how many others wait, the node panel opens on the first item that asked,
  and each item is answered on its own. `pdo wait-user` and the dialogs of the harness work from
  every item, no longer from the last one only.
- `pdo node recover` without `--iter` recovers the interrupted item of a collection, no longer the
  one its node speaks for, which may be at work.
