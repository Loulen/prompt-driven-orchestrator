---
level: minor
api: minor
---

- Extensions (contract 1.9): a `run/new` section receives every repository chosen in New Run,
  `context.repositories`: the main one first, then the others. `context.repository` is unchanged.
  An extension that relies on the new field asks for contract 1.9.
