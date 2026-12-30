---
level: patch
---

- After a restart of PDO (an Update, for instance), an agent still at work on a Runner is no longer
  taken for dead, and its session closed, when that Runner links again. PDO keeps what the Runner
  declares alive, and waits for its first report before it calls a session dead.
- Recover of an interrupted node resumes its conversation when its Run was moved to another Runner
  since (set aside, or drained), and when its Runner no longer has that conversation but PDO does.
  When it cannot, it gives the real reason. On a Run still set aside, it is refused at once and
  leaves nothing in the journal.
