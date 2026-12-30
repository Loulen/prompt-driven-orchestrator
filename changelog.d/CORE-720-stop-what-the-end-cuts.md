---
level: patch
---

- A node still at work when its Run completes, is skipped or fails is now shown "Stopped", with the
  reason (`the Run completed while this node was at work`), its timer stopped and its last terminal
  output kept. It stayed "Running" for ever on a Run that was over. When a Run ends does not change.
