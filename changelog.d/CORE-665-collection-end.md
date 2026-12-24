---
level: patch
---

- In a pipeline that waits for its started nodes, a collection no longer ends the Run too early or too late. The Run used to halt, or complete, while other laps or a node launched by the collection were still at work, and to stay "running" for ever when the collection reached End before another node was done.
