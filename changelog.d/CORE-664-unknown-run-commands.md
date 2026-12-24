---
level: patch
---

- A command sent to a Run that does not exist answers "run not found" and writes nothing. Killing, skipping, completing, renaming or injecting with a mistyped Run id used to answer "ok". A refused `start_node` no longer leaves a `command_issued` event.
- Starting a node of an ended Run while the session cap is reached no longer reopens that Run: a refused Start leaves the Run as it was.
- Retrying a node of an ended Run no longer reopens that Run when the retry is refused, for example because its sandbox was never prepared or its lost Runner cannot be replaced.
- Resuming or reopening a Run whose sandbox cannot be prepared leaves the Run as it was, instead of `running` with nothing live. A second Resume or Reopen while the sandbox is being prepared is refused, instead of starting another preparation. The container a refused Resume or Reopen started on an ended Run is stopped, unless the shell or the Pipeline Manager of that Run is open in it.
- A Run that ended before its sandbox was ready no longer says the preparation is in progress: `sandbox_prep` reads `failed`, the "Preparing the sandbox" banner goes away, and a refused Start, Retry or Restart says to resume or reopen the Run.
- Recovering a node of an ended Run no longer reopens that Run when the recovery is refused. At the session cap, a recovery that would resume the session is refused with `session_cap_reached`, where it used to answer that the node was queued although nothing queued it.
