---
level: patch
---

- A Run that halts, or is cancelled, while one of its nodes is being launched now stops that node too. It used to work on in the ended Run and read "Running" for ever. Two nodes that end a Run at the same moment no longer write its end twice.
