---
level: patch
---

- A Retry is no longer refused, nor its loop left stuck, when PDO moves the Run forward at the same
  moment (its pipeline file was just written, for instance): the reset is now seen as one step.
