---
level: minor
api: minor
---

- An extension can impose the Sandbox on the Runs of the daemon's machine
  (`Host::impose_sandbox(Some(SandboxFloor::Sandboxed))`, `None` lifts it). It applies where a Run
  is placed: a Run without a choice that lands there runs in the profile `full`; one that chose
  `off` is not refused, it waits for a remote Runner (`AssignmentRequest::embedded_excluded` tells
  the provider). A Run on a provided Runner and a session outside a Run are not concerned. Without
  Docker the Run fails, it never falls back to the host.
- New Run says who imposes the Sandbox, what "Default" and "Off" then lead to, and warns when
  Docker is missing. `GET /settings` gives it as `sandbox_floor`, a raised Run as
  `sandbox_imposed_by`.
