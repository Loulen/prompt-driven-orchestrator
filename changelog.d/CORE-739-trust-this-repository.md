---
level: patch
---

- Claude Code's new trust questions, "Trust this repository?" and "Trust this folder?" (seen on
  2.1.358), are recognized like the older "Quick safety check": within seconds the node shows
  "Awaiting you" with the line to choose and a warning that the cursor starts on "No, exit".
  Choosing "No, exit" fails the node with what was asked instead of "session died". Review
  comments sent to a Pipeline Manager that stands on one of these questions are held until it is
  answered, instead of being typed into it.
