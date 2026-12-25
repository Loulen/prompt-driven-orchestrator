---
level: patch
---

- In a pipeline that waits for its started nodes, a legacy loop node whose done port leads to both End and another node no longer leaves the Run "running" for ever: the Run ends once that node is done.
