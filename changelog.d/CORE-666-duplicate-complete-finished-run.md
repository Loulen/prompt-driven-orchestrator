---
level: patch
---

- Running `pdo complete` again on a finished Run now says the node is already complete and exits 0, instead of claiming that the node failed. `pdo skip` says so too when it changes nothing.
- `pdo fail` on a node that is already over no longer fails or interrupts its Run: it changes nothing and says so. When a `pdo skip` and a `pdo complete` reach the same node one after the other, the second one changes nothing and says so.
- When `pdo complete` is refused because the node or its Run already ended, the message no longer claims that the node is now failed.
- `make demo-daemon` refuses at once a port that browsers block (6666, for instance), instead of waiting 60 seconds.
