---
level: patch
---

- A change made to a pipeline file outside PDO is no longer lost when a save follows within a second: it is kept as an "external edit" version, merged into the draft, and the open editors say so.
