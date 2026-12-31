---
level: patch
---

- A collection that leads to End with a "reason:" now halts the Run with that reason, read on the
  first item of the list. The Run used to end completed and the reason was lost. An empty list
  halts it too; an edge with a condition is unchanged.
