---
level: patch
---

- A Run set aside keeps its conversation: its transcript, its search and its cost read from the
  daemon's copy until it resumes, where they came up empty.
- A node that waits with proposed answers (`pdo wait-user --option`, `--multi`) still proposes them
  after its Run was set aside, then resumed without an answer.
