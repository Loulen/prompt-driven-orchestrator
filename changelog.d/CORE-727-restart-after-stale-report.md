---
level: patch
---

- Restarting a node on a provided Runner no longer stops its agent and then refuses to start it
  again. Starting the Pipeline Manager right after stopping it no longer answers that it is already
  running, nor leaves a running Pipeline Manager that PDO shows as stopped.
