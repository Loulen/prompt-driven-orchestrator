---
level: patch
---

- Archiving a Run keeps the name and the status of its open tab, and End keeps its check when the Run had completed. Opening an archived Run, or reloading its page, no longer shows its pipeline's name first.
- A node still at work when its Run is archived reads stopped from then on: its timer no longer runs on.
- A Run or a pipeline slow to open no longer takes the center back from the Run, the pipeline, the Trigger, the tab or the page opened after it. A click on the tab already in front gives up a link still opening: the address names that tab again.
- A link to a mounted page follows the same rule: the last thing asked for keeps the center, whichever answers first. A link to a page nobody mounted gives the address back to what is on screen.
- The way back to the parent of a child Run shows over that child Run only, no longer over a pipeline opened after it.
