---
level: minor
---

- Retry on a node inside a collection runs again only the item you look at: the other items keep
  their results and their live sessions, what follows the collection runs again once the item is
  done, and the Run ends. It used to delete finished results and leave the Run running forever.
  `pdo node retry` and its preview take `--iter <n>` to name the item; without it, the node's
  latest item runs again.
