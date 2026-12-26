---
level: minor
---

- Retry on a node inside a collection runs again only the item you look at: the other items keep
  their results and their live sessions, and what follows the collection runs again once the item
  is done. The Run then ends, or waits for you if another item failed. It used to delete finished
  results and leave the Run running forever. `pdo node retry` and its preview take `--iter <n>` to
  name the item; without it, the node's latest item runs again.
- A Run whose collection has a failed or stopped item, and nothing left at work, now waits for you
  and names the item, instead of staying running forever.
