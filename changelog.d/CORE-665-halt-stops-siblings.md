---
level: patch
---

- A Run halted by an edge to End with a reason now stops the nodes still at work, and each says why. They used to read "Running" for ever, their timer going on. Cancelling a Run also stops every running lap of a collection, not only the latest.
