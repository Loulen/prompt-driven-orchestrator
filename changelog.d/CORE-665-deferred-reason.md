---
level: patch
---

- In a pipeline that waits for its started nodes, a Run that left on an edge to End with a reason keeps that reason when the last node to finish also leads to End. The Run used to end "completed" and the reason was lost.
