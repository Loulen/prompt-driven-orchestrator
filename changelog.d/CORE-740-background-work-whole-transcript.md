---
level: patch
---

- A node stays "Running" while the subagent, command or monitor its agent launched in the background
  still works, however much the agent wrote since the launch. Past 256 KiB of transcript, PDO forgot
  that work: it could show "Awaiting you" for nothing, complete the node or set its Run aside, which
  cut the work short.
- Background work launched before a stopped session was resumed no longer counts: it died with that
  session. A job with no end, such as a dev server, now keeps its node "Running" until it ends, the
  agent stops it or the session is resumed; the agent calls `pdo wait-user` to ask you something
  meanwhile.
