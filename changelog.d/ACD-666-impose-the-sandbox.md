---
level: minor
api: minor
---

- An extension (contract 1.8) can impose the Sandbox on the Runs of the daemon's machine
  (`Host::impose_sandbox(Some(SandboxFloor::Sandboxed))`, `None` lifts it). It applies where a Run
  is placed: a Run without a choice that lands there runs in the profile `full`; one that chose
  `off` is not refused, it waits for a remote Runner (`AssignmentRequest::embedded_excluded` tells
  the provider). A Run on a provided Runner and a session outside a Run are not concerned. Without
  Docker the Run fails, it never falls back to the host. What an installed extension imposes holds
  from the start of the daemon, before its process answers.
- The `start` of an installed extension can call its Host; the calls were refused until it returned.
- New Run says who imposes the Sandbox, what "Default" and "Off" then lead to, and warns when
  Docker is missing. `GET /settings` gives it as `sandbox_floor`, a raised Run as
  `sandbox_imposed_by`.
