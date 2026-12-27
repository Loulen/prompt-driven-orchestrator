---
level: patch
---

- On an ended Run that runs in a sandbox, Start manager, "Send to manager", Retry, Start, Restart,
  Skip, Recover and the Manager's commands that reopen the Run bring its container up first. They
  used to answer that all went well, then the session died in the stopped container. When the
  container cannot be brought up, the gesture is refused with the cause and the Run stays as it was.
- A Skip that is refused no longer reopens an ended Run.
