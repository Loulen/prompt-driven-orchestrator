---
level: minor
api: minor
---

- Give a Run a secret while it runs: `pdo secret set <NAME>` reads it without echo (or on the
  standard input), and every node of that Run uses it with `pdo secret exec <NAME> -- <command>`,
  which sets the variable for that command only. `pdo secret list` shows the names; no command and
  no event shows a value. Whoever can answer a node of the Run can give one. The secret is erased
  when the Run ends, a child Run or another Run never sees it, and the kept transcript shows
  `[masked by PDO]` in its place. Each node is told how to use one.
- API: `PUT /runs/{run_id}/secrets/{name}`, `GET /runs/{run_id}/secrets` (names only), the event
  `run_secret_given` and the Run's `secrets`.
- Extensions (contract 1.8): `RunnerPrivateDirs` gains `put_secret`, `secret_names` and
  `remove_secrets`, for a provided Runner whose sessions run as another Unix user; without them, a
  secret given to one of its Runs is refused with a reason. A provided Runner of an earlier version
  refuses it too: update its `pdo`.
