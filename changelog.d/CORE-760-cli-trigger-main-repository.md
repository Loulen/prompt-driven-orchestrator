---
level: patch
---

- `pdo trigger create` and `update`: a Trigger given secondary repositories (`--secondary-repo`,
  `--read-only-repo`), or a new main one (`--repo`), now fires. Its main repository was missing
  from the list, or was still the former one, and every fire was refused. A Trigger already stored
  that way is repaired by `pdo trigger update <id> --repo <main>`.
