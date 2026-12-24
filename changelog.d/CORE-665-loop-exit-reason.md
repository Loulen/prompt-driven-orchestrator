---
level: patch
---

- A loop that is out of laps, or closed by hand, and leaves through an edge to End with a reason now ends its Run "halted" with that reason. Depending on the order of the edges in the pipeline, the Run could end "completed" and the reason was lost.
