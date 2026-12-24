---
level: patch
---

- A command sent to a Run that does not exist answers "run not found" and writes nothing. Killing, skipping, completing, renaming or injecting with a mistyped Run id used to answer "ok". A refused `start_node` no longer leaves a `command_issued` event.
